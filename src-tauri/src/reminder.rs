use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Local, Timelike};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;
use crate::model::{MINUTES_PER_DAY, Task};

/// 到点之后的容错窗口。
///
/// 不做「分钟精确相等」判断：系统休眠恢复、或者线程调度漂移，
/// 都可能让某一分钟整个被跳过。只要还在窗口内就补发。
const GRACE_MINUTES: i64 = 5;

/// 轮询间隔。一分钟内至少检查一次，加上容错窗口足够稳。
const TICK_INTERVAL: Duration = Duration::from_secs(30);

/// 去重记录保留天数
const KEEP_DAYS: i64 = 7;

/// 「这条任务今天提醒过没有」的记录。
///
/// 为什么不记在 Task 上：前端是任务数据的权威，Rust 侧若偷偷改 Task 字段，
/// 下一次前端保存就会把它覆盖回去，同一条提醒会被反复弹出来。
/// 把调度状态和用户数据分开存，两边互不干扰。
#[derive(Debug, Default)]
pub struct ReminderLog {
    path: PathBuf,
    sent: BTreeMap<u64, String>, // task id -> yyyy-mm-dd
}

impl ReminderLog {
    pub fn load(path: PathBuf) -> Self {
        let sent = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BTreeMap<u64, String>>(&raw).ok())
            .unwrap_or_default();

        Self { path, sent }
    }

    pub fn already_sent(&self, id: u64, day: &str) -> bool {
        self.sent.get(&id).is_some_and(|last| last == day)
    }

    pub fn mark_sent(&mut self, id: u64, day: &str) {
        self.sent.insert(id, day.to_string());
        self.prune();
        self.save();
    }

    /// 只保留最近若干天，避免文件无限增长
    fn prune(&mut self) {
        let cutoff = (Local::now() - chrono::Duration::days(KEEP_DAYS))
            .format("%Y-%m-%d")
            .to_string();
        self.sent.retain(|_, day| day.as_str() >= cutoff.as_str());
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
    let minute_of_day = i64::from(now.hour()) * 60 + i64::from(now.minute());
    let today = now.format("%Y-%m-%d").to_string();

    let due: Vec<Task> = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        let Ok(log) = state.reminders.lock() else {
            return;
        };

        store
            .tasks
            .iter()
            .filter(|task| !task.done)
            .filter(|task| is_due(task, minute_of_day))
            .filter(|task| !log.already_sent(task.id, &today))
            .cloned()
            .collect()
    };

    for task in due {
        notify(app, &task);
        if let Ok(mut log) = state.reminders.lock() {
            log.mark_sent(task.id, &today);
        }
    }
}

/// 当前这一分钟是否落在任务的提醒窗口内。跨午夜也要算对。
fn is_due(task: &Task, minute_of_day: i64) -> bool {
    let Some(target) = task.remind_at else {
        return false;
    };

    let day = i64::from(MINUTES_PER_DAY);
    let target = i64::from(target) % day;

    // 23:59 的提醒，在次日 00:03 检查时 elapsed = 4，仍算命中
    let elapsed = (minute_of_day + day - target) % day;
    elapsed < GRACE_MINUTES
}

fn notify(app: &AppHandle, task: &Task) {
    // 带上时刻，用户一眼能确认是哪条提醒（同一天可能设了好几个）
    let body = match task.remind_label() {
        Some(label) => format!("{label}  {}", task.title),
        None => task.title.clone(),
    };

    if let Err(err) = app
        .notification()
        .builder()
        .title("待办提醒")
        .body(body)
        .show()
    {
        eprintln!("[todo] 发送通知失败：{err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Priority;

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

    #[test]
    fn fresh_log_has_nothing_sent() {
        let dir = tempfile::tempdir().unwrap();
        let log = ReminderLog::load(dir.path().join("reminders.json"));
        assert!(!log.already_sent(1, "2026-12-08"));
    }

    #[test]
    fn mark_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");

        let mut log = ReminderLog::load(path.clone());
        log.mark_sent(1, "2026-12-08");
        assert!(log.already_sent(1, "2026-12-08"));

        let reloaded = ReminderLog::load(path);
        assert!(reloaded.already_sent(1, "2026-12-08"), "重启后不该重复提醒");
        assert!(!reloaded.already_sent(1, "2026-12-09"), "换一天应该重新提醒");
    }

    #[test]
    fn corrupt_log_is_ignored_instead_of_crashing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");
        fs::write(&path, "这不是 json").unwrap();

        let log = ReminderLog::load(path);

        assert!(!log.already_sent(1, "2026-12-08"), "坏文件当作没提醒过");
    }

    #[test]
    fn stale_entries_are_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = ReminderLog::load(dir.path().join("reminders.json"));
        log.sent.insert(9, "2000-01-01".to_string());

        log.mark_sent(1, "2026-12-08");

        assert!(!log.sent.contains_key(&9), "过期记录应被清理");
        assert!(log.sent.contains_key(&1));
    }

    #[test]
    fn due_within_grace_window() {
        let task = task_with_reminder(9 * 60); // 09:00
        assert!(is_due(&task, 9 * 60), "整点命中");
        assert!(is_due(&task, 9 * 60 + 4), "窗口内命中");
        assert!(!is_due(&task, 9 * 60 - 1), "提前一分钟不该触发");
        assert!(!is_due(&task, 9 * 60 + 5), "超出窗口不该触发");
    }

    #[test]
    fn due_handles_midnight_wrap() {
        let task = task_with_reminder(1439); // 23:59
        assert!(is_due(&task, 1439));
        assert!(is_due(&task, 0), "次日 00:00 仍在窗口内");
        assert!(is_due(&task, 3));
        assert!(!is_due(&task, 5));
    }

    #[test]
    fn task_without_reminder_is_never_due() {
        let mut task = task_with_reminder(600);
        task.remind_at = None;
        assert!(!is_due(&task, 600));
    }

    #[test]
    fn day_boundary_is_1440() {
        assert_eq!(MINUTES_PER_DAY, 1440);
    }
}
