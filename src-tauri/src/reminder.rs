use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Local, Timelike};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;
use crate::model::{MINUTES_PER_DAY, Task};

/// 跨午夜补发窗口。
///
/// 23:59 的提醒，次日 00:03 才检查到时仍算「昨天那次」。超出这个窗口就不再补，
/// 否则第二天一整天都会被昨天的提醒反复命中。
const GRACE_MINUTES: i64 = 5;

/// 轮询间隔。一分钟内至少检查一次。
const TICK_INTERVAL: Duration = Duration::from_secs(30);

/// 去重记录保留天数
const KEEP_DAYS: i64 = 7;

/// 一条「已提醒」记录。
///
/// **必须带上分钟数**。去重键只用「任务 + 日期」是不够的：用户把 17:14 改成 18:00
/// 时那是另一次提醒，只按日期去重会把它整个吞掉——而这正是用户改时间时的意图，
/// 改完却什么都不弹是最难解释的失败。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Mark {
    day: String,
    minute: u16,
}

/// 「这条任务的这个时刻提醒过没有」的记录。
///
/// 为什么不记在 Task 上：前端是任务数据的权威，Rust 侧若偷偷改 Task 字段，
/// 下一次前端保存就会把它覆盖回去，同一条提醒会被反复弹出来。
/// 把调度状态和用户数据分开存，两边互不干扰。
#[derive(Debug, Default)]
pub struct ReminderLog {
    path: PathBuf,
    sent: BTreeMap<u64, Mark>,
}

impl ReminderLog {
    pub fn load(path: PathBuf) -> Self {
        // 旧格式是 {"id": "yyyy-mm-dd"}，没有时刻信息，无法判断是否对应现在这个时刻。
        // 解析失败即视为空记录：升级当天最多重复弹一次，比静默漏掉一条提醒好。
        let sent = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BTreeMap<u64, Mark>>(&raw).ok())
            .unwrap_or_default();

        Self { path, sent }
    }

    fn already_sent(&self, id: u64, day: &str, minute: u16) -> bool {
        self.sent
            .get(&id)
            .is_some_and(|mark| mark.day == day && mark.minute == minute)
    }

    fn mark_sent(&mut self, id: u64, day: &str, minute: u16) {
        self.sent.insert(
            id,
            Mark {
                day: day.to_string(),
                minute,
            },
        );
        self.prune();
        self.save();
    }

    /// 只保留最近若干天，避免文件无限增长
    fn prune(&mut self) {
        let cutoff = (Local::now() - chrono::Duration::days(KEEP_DAYS))
            .format("%Y-%m-%d")
            .to_string();
        self.sent
            .retain(|_, mark| mark.day.as_str() >= cutoff.as_str());
    }

    fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.sent) {
            let _ = fs::write(&self.path, json);
        }
    }
}

/// 起一个后台线程轮询。
///
/// 不用前端 setInterval：WebView2 窗口最小化后，页面里的定时器会被浏览器节流
/// 到分钟级甚至更久，提醒会迟到或直接错过。进程内的原生线程不受这个限制。
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        // 让应用先把窗口画出来，别在启动瞬间抢资源
        std::thread::sleep(Duration::from_secs(2));

        loop {
            tick(&app);
            std::thread::sleep(TICK_INTERVAL);
        }
    });
}

fn tick(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let now = Local::now();
    let now_minute = i64::from(now.hour()) * 60 + i64::from(now.minute());
    let today = now.format("%Y-%m-%d").to_string();
    let yesterday = (now - chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();

    // 待提醒的任务，以及这条提醒归属于哪一天
    let mut due: Vec<(Task, String)> = Vec::new();

    {
        let Ok(store) = state.store.lock() else {
            return;
        };
        let Ok(log) = state.reminders.lock() else {
            return;
        };

        for task in store.tasks.iter().filter(|task| !task.done) {
            let Some(day) = due_day(task, now_minute, &today, &yesterday) else {
                continue;
            };
            let Some(minute) = task.remind_at else {
                continue;
            };
            if log.already_sent(task.id, &day, minute) {
                continue;
            }

            due.push((task.clone(), day));
        }
    }

    for (task, day) in due {
        // 通知发不出去就不要记已发送，下一轮（30 秒后）会再试。
        // 否则系统通知被禁用一次，当天的提醒就被永久吞掉了。
        if !notify(app, &task) {
            continue;
        }

        if let (Ok(mut log), Some(minute)) = (state.reminders.lock(), task.remind_at) {
            log.mark_sent(task.id, &day, minute);
        }
    }
}

/// 判断任务此刻是否该提醒；该提醒时返回这条提醒**归属的日期**。
///
/// 与旧实现的区别：不再拿「5 分钟窗口」当作是否提醒的闸门。只要当天目标时刻已过、
/// 且这次（任务 + 日期 + 时刻）还没提醒过，就该补发。否则应用在提醒时刻没运行、
/// 或者系统休眠过了点，一旦超出窗口这条提醒就永久漏掉——用户看到的正是「设了时间没反应」。
fn due_day(task: &Task, now_minute: i64, today: &str, yesterday: &str) -> Option<String> {
    let day = i64::from(MINUTES_PER_DAY);
    let target = i64::from(task.remind_at?) % day;

    if now_minute >= target {
        return Some(today.to_string());
    }

    // 跨午夜：23:59 的提醒在次日 00:03 检查时，仍算「昨天那次」。
    // 归属日期必须是昨天，否则标记成今天会让今晚 23:59 不再提醒。
    let into_new_day = now_minute + day - target;
    (into_new_day < GRACE_MINUTES).then(|| yesterday.to_string())
}

/// 发通知，返回是否真的发出去了。
fn notify(app: &AppHandle, task: &Task) -> bool {
    // 带上时刻，用户一眼能确认是哪条提醒（同一天可能设了好几个）
    let body = match task.remind_label() {
        Some(label) => format!("{label}  {}", task.title),
        None => task.title.clone(),
    };

    match app
        .notification()
        .builder()
        .title("待办提醒")
        .body(body)
        .show()
    {
        Ok(()) => true,
        Err(err) => {
            eprintln!("[todo] 发送通知失败：{err}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Priority;

    const TODAY: &str = "2026-12-08";
    const YESTERDAY: &str = "2026-12-07";

    fn task_with_reminder(minute: u16) -> Task {
        Task {
            id: 1,
            title: "喝水".into(),
            done: false,
            created_at: 0,
            updated_at: 0,
            remind_at: Some(minute),
            priority: Priority::Normal,
            tags: Vec::new(),
            due_at: None,
            list_id: 0,
            order: 0,
        }
    }

    fn due(task: &Task, now_minute: i64) -> Option<String> {
        due_day(task, now_minute, TODAY, YESTERDAY)
    }

    #[test]
    fn fresh_log_has_nothing_sent() {
        let dir = tempfile::tempdir().unwrap();
        let log = ReminderLog::load(dir.path().join("reminders.json"));
        assert!(!log.already_sent(1, TODAY, 9 * 60));
    }

    #[test]
    fn mark_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");

        let mut log = ReminderLog::load(path.clone());
        log.mark_sent(1, TODAY, 9 * 60);
        assert!(log.already_sent(1, TODAY, 9 * 60));

        let reloaded = ReminderLog::load(path);
        assert!(reloaded.already_sent(1, TODAY, 9 * 60), "重启后不该重复提醒");
        assert!(!reloaded.already_sent(1, "2026-12-09", 9 * 60), "换一天要重新提醒");
    }

    /// 用户把提醒时间从 17:14 改到 18:00，当天必须能再提醒一次。
    #[test]
    fn changing_time_rearms_same_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = ReminderLog::load(dir.path().join("reminders.json"));

        log.mark_sent(1, TODAY, 17 * 60 + 14);
        assert!(!log.already_sent(1, TODAY, 18 * 60), "改了时刻应当重新提醒");
        assert!(log.already_sent(1, TODAY, 17 * 60 + 14), "原时刻仍算已提醒");
    }

    /// 旧格式 {"id": "日期"} 没有时刻信息，应被丢弃而不是继续挡住当天的提醒。
    #[test]
    fn legacy_log_without_minute_is_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");
        fs::write(&path, r#"{"1":"2026-12-08"}"#).unwrap();

        let log = ReminderLog::load(path);

        assert!(
            !log.already_sent(1, TODAY, 17 * 60 + 14),
            "旧记录不该让当天的提醒失效"
        );
    }

    #[test]
    fn corrupt_log_is_ignored_instead_of_crashing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");
        fs::write(&path, "这不是 json").unwrap();

        let log = ReminderLog::load(path);

        assert!(!log.already_sent(1, TODAY, 9 * 60), "坏文件当作没提醒过");
    }

    #[test]
    fn stale_entries_are_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = ReminderLog::load(dir.path().join("reminders.json"));
        log.sent.insert(
            9,
            Mark {
                day: "2000-01-01".into(),
                minute: 540,
            },
        );

        log.mark_sent(1, TODAY, 540);

        assert!(!log.sent.contains_key(&9), "过期记录应被清理");
        assert!(log.sent.contains_key(&1));
    }

    #[test]
    fn due_exactly_on_target() {
        assert_eq!(due(&task_with_reminder(9 * 60), 9 * 60).as_deref(), Some(TODAY));
    }

    #[test]
    fn already_passed_today_still_due() {
        // 旧实现用 5 分钟窗口，过了就永久漏掉；现在只要求「当天已过」
        assert_eq!(
            due(&task_with_reminder(9 * 60), 17 * 60 + 30).as_deref(),
            Some(TODAY),
            "应用 17:30 才启动，09:00 的提醒仍应补发"
        );
    }

    #[test]
    fn future_reminder_is_not_due() {
        assert_eq!(due(&task_with_reminder(18 * 60), 17 * 60 + 30), None);
    }

    #[test]
    fn one_minute_early_is_not_due() {
        assert_eq!(due(&task_with_reminder(9 * 60), 9 * 60 - 1), None);
    }

    #[test]
    fn midnight_wrap_belongs_to_yesterday() {
        // 23:59 的提醒，次日 00:03 还在补发窗口内，且归属昨天
        assert_eq!(due(&task_with_reminder(1439), 3).as_deref(), Some(YESTERDAY));
        assert_eq!(due(&task_with_reminder(1439), 0).as_deref(), Some(YESTERDAY));
        // 超出窗口就放弃，否则一整天都会被昨天的提醒命中
        assert_eq!(due(&task_with_reminder(1439), 5), None);
    }

    #[test]
    fn task_without_reminder_is_never_due() {
        let mut task = task_with_reminder(600);
        task.remind_at = None;
        assert_eq!(due(&task, 600), None);
    }

    #[test]
    fn day_boundary_is_1440() {
        assert_eq!(MINUTES_PER_DAY, 1440);
    }
}
