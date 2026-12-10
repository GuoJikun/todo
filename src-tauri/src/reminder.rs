use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone, Timelike};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;
use crate::model::{DUE_REMINDER_MINUTE, Repeat, Task};

/// 跨午夜补发窗口。
///
/// 23:59 的提醒，次日 00:03 才检查到时仍算「昨天那次」。超出这个窗口就不再补，
/// 否则第二天一整天都会被昨天的提醒反复命中。
const GRACE_MINUTES: i64 = 5;

/// 轮询间隔。一分钟内至少检查一次。
const TICK_INTERVAL: Duration = Duration::from_secs(30);

/// 单次提醒的补发窗口。
///
/// 应用那一刻没运行、或者系统在休眠，隔一天再补发还算有意义；隔一周才突然
/// 弹一条「今天 15:30」的通知只会让人困惑，所以超过一天就当作已经错过。
const LOOKBACK_SECS: i64 = 86_400;

/// 去重记录保留时长
const KEEP_SECS: i64 = 7 * 86_400;

/// 一条「已提醒」记录。
///
/// 键是**目标时刻的绝对 Unix 秒**，而不是「日期 + 分钟」。提醒的语义有三种
/// （单次 / 每天 / 截止日兜底），绝对时刻是它们唯一的共同答案：
/// 只要这个时刻已经提醒过就不再弹，改了时间自然就是另一个时刻，会重新提醒。
///
/// 为什么不记在 Task 上：前端是任务数据的权威，Rust 侧若偷偷改 Task 字段，
/// 下一次前端保存就会把它覆盖回去，同一条提醒会被反复弹出来。
#[derive(Debug, Default)]
pub struct ReminderLog {
    path: PathBuf,
    /// 任务 id → 已提醒过的目标时刻
    sent: BTreeMap<String, Vec<i64>>,
}

impl ReminderLog {
    pub fn load(path: PathBuf) -> Self {
        // 旧格式是 {"id": {"day": "...", "minute": 540}}，键是数字、值是对象。
        // 现在键是字符串、值是数组，解析失败即视为空记录：升级当天最多重复弹
        // 一次，比静默漏掉一条好。
        let sent = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BTreeMap<String, Vec<i64>>>(&raw).ok())
            .unwrap_or_default();

        Self { path, sent }
    }

    fn already_sent(&self, id: &str, at: i64) -> bool {
        self.sent
            .get(id)
            .is_some_and(|list| list.contains(&at))
    }

    fn mark_sent(&mut self, id: &str, at: i64) {
        let entry = self.sent.entry(id.to_string()).or_default();
        if !entry.contains(&at) {
            entry.push(at);
        }
        self.prune();
        self.save();
    }

    /// 只保留最近若干天，避免文件随任务数量无限增长
    fn prune(&mut self) {
        let cutoff = Local::now().timestamp() - KEEP_SECS;
        self.sent.retain(|_, list| {
            list.retain(|at| *at >= cutoff);
            !list.is_empty()
        });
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
    let mut due: Vec<(String, String, i64)> = Vec::new();

    {
        let Ok(store) = state.store.lock() else {
            return;
        };
        let Ok(log) = state.reminders.lock() else {
            return;
        };

        for task in store.tasks.iter().filter(|task| !task.done) {
            let Some(target) = target_at(task, now) else {
                continue;
            };
            if log.already_sent(&task.id, target) {
                continue;
            }

            due.push((task.id.clone(), body_for(task, now), target));
        }
    }

    for (id, body, target) in due {
        // 通知发不出去就不要记已发送，下一轮（30 秒后）会再试。
        // 否则系统通知被禁用一次，当天的提醒就被永久吞掉了。
        if !notify(app, &body) {
            continue;
        }

        if let Ok(mut log) = state.reminders.lock() {
            log.mark_sent(&id, target);
        }
    }
}

/// 算出这条任务「此刻该不该响」，该响时返回这次提醒的目标时刻。
///
/// 三种来源按优先级：显式提醒（带 repeat）> 截止日兜底。任务同时设了提醒和
/// 截止日时，用户明确指定的那个更可信，截止日不再额外弹一条。
fn target_at(task: &Task, now: DateTime<Local>) -> Option<i64> {
    if let Some(at) = task.remind_at {
        return match task.repeat {
            Repeat::Once => {
                let elapsed = now.timestamp() - at;
                (0..=LOOKBACK_SECS).contains(&elapsed).then_some(at)
            }
            Repeat::Daily => daily_occurrence(at, now),
        };
    }

    // 只设了截止日期：当天 9:00 提醒一次，省得用户还要另外设个提醒。
    // 过了当天就不再补——「昨天该交的东西」今天弹出来没有意义。
    let due = task.due_at?;
    let target = due + DUE_REMINDER_MINUTE * 60;
    let now = now.timestamp();
    (now >= target && now < due + 86_400).then_some(target)
}

/// 每日提醒在今天该响的时刻。
fn daily_occurrence(at: i64, now: DateTime<Local>) -> Option<i64> {
    let source = Local.timestamp_opt(at, 0).single()?;
    let today = now
        .date_naive()
        .and_hms_opt(source.hour(), source.minute(), 0)?;
    // 夏令时跳过的时刻没有对应的时间戳，取最早的那个即可，不必报错
    let target = Local.from_local_datetime(&today).earliest()?.timestamp();

    if now.timestamp() >= target {
        return Some(target);
    }

    // 跨午夜：23:59 的提醒在次日 00:03 检查时，仍算「昨天那次」。
    // 否则标记成今天会让今晚 23:59 不再提醒。窗口两端都算在内，
    // 恰好 5 分钟时仍补发——差一秒就漏掉一整天的提醒，太苛刻。
    let yesterday = target - 86_400;
    let into_new_day = now.timestamp() - yesterday;
    (0..=GRACE_MINUTES * 60)
        .contains(&into_new_day)
        .then_some(yesterday)
}

/// 通知正文。带上时刻，用户一眼能确认是哪条提醒（同一天可能设了好几个）。
fn body_for(task: &Task, now: DateTime<Local>) -> String {
    match task.remind_label(now) {
        Some(label) => format!("{label}  {}", task.title),
        // 没有显式提醒时只可能是截止日兜底
        None => format!("今天截止  {}", task.title),
    }
}

/// 发通知，返回是否真的发出去了。
fn notify(app: &AppHandle, body: &str) -> bool {
    match app
        .notification()
        .builder()
        .title("待办提醒")
        .body(body)
        .show()
    {
        Ok(()) => true,
        Err(err) => {
            log::warn!("发送通知失败：{err}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Priority;

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 10, hour, minute, 0)
            .single()
            .unwrap()
    }

    fn task() -> Task {
        Task {
            id: "t1".into(),
            title: "喝水".into(),
            done: false,
            completed_at: None,
            created_at: 0,
            updated_at: 0,
            remind_at: None,
            repeat: Repeat::Once,
            priority: Priority::Normal,
            tags: Vec::new(),
            due_at: None,
            list_id: 0,
            order: 0,
        }
    }

    fn stamp(day: u32, hour: u32, minute: u32) -> i64 {
        Local
            .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
            .single()
            .unwrap()
            .timestamp()
    }

    #[test]
    fn once_in_the_future_does_not_fire() {
        let mut item = task();
        item.remind_at = Some(stamp(10, 15, 0));
        assert_eq!(target_at(&item, at(9, 0)), None);
    }

    #[test]
    fn once_just_passed_fires_with_its_own_timestamp() {
        let mut item = task();
        item.remind_at = Some(stamp(10, 8, 50));
        assert_eq!(target_at(&item, at(9, 0)), Some(stamp(10, 8, 50)));
    }

    #[test]
    fn once_from_long_ago_is_dropped() {
        let mut item = task();
        item.remind_at = Some(stamp(7, 9, 0));
        assert_eq!(target_at(&item, at(9, 0)), None, "过期太久不该突然弹出来");
    }

    #[test]
    fn daily_fires_today_once_the_time_has_come() {
        let mut item = task();
        item.repeat = Repeat::Daily;
        item.remind_at = Some(stamp(3, 8, 0)); // 只取时分

        assert_eq!(target_at(&item, at(9, 0)), Some(stamp(10, 8, 0)));
    }

    #[test]
    fn daily_waits_when_the_time_is_still_ahead() {
        let mut item = task();
        item.repeat = Repeat::Daily;
        item.remind_at = Some(stamp(3, 8, 0));

        assert_eq!(target_at(&item, at(7, 59)), None);
    }

    #[test]
    fn daily_crosses_midnight_within_the_grace_window() {
        let mut item = task();
        item.repeat = Repeat::Daily;
        item.remind_at = Some(stamp(3, 23, 57));

        // 次日 00:02 检查时，昨天 23:57 那次仍该补发，且归属于昨天
        assert_eq!(target_at(&item, at(0, 2)), Some(stamp(9, 23, 57)));
    }

    #[test]
    fn daily_does_not_backfill_a_missed_day() {
        let mut item = task();
        item.repeat = Repeat::Daily;
        item.remind_at = Some(stamp(3, 23, 57));

        // 早上 8 点不该补发昨天深夜那次
        assert_eq!(target_at(&item, at(8, 0)), None);
    }

    #[test]
    fn due_date_without_reminder_fires_at_nine() {
        let mut item = task();
        item.due_at = Some(stamp(10, 0, 0));

        assert_eq!(target_at(&item, at(8, 59)), None);
        assert_eq!(target_at(&item, at(9, 0)), Some(stamp(10, 9, 0)));
        assert_eq!(
            target_at(&item, at(20, 0)),
            Some(stamp(10, 9, 0)),
            "当天晚些时候启动也该补发"
        );
    }

    #[test]
    fn due_date_does_not_fire_on_the_next_day() {
        let mut item = task();
        item.due_at = Some(stamp(9, 0, 0));

        assert_eq!(target_at(&item, at(10, 0)), None, "昨天的截止不该今天再弹");
    }

    #[test]
    fn explicit_reminder_wins_over_due_fallback() {
        let mut item = task();
        item.due_at = Some(stamp(10, 0, 0));
        item.remind_at = Some(stamp(10, 14, 0));

        assert_eq!(
            target_at(&item, at(9, 30)),
            None,
            "用户指定了提醒时刻，就不该再按截止日 9:00 弹"
        );
        assert_eq!(target_at(&item, at(14, 1)), Some(stamp(10, 14, 0)));
    }

    #[test]
    fn body_mentions_daily_once_and_due() {
        let now = at(9, 0);

        let mut item = task();
        item.remind_at = Some(stamp(10, 9, 30));
        assert_eq!(body_for(&item, now), "今天 09:30  喝水");

        item.repeat = Repeat::Daily;
        assert_eq!(body_for(&item, now), "每天 09:30  喝水");

        let mut plain = task();
        plain.due_at = Some(stamp(10, 0, 0));
        assert_eq!(body_for(&plain, now), "今天截止  喝水");
    }

    #[test]
    fn dedupe_is_keyed_by_task_and_exact_moment() {
        let mut log = ReminderLog::default();
        // 用当前时间：去重记录只保留七天，1970 年的时间戳写进去就会被裁掉
        let base = Local::now().timestamp();

        assert!(!log.already_sent("t1", base));
        log.mark_sent("t1", base);

        assert!(log.already_sent("t1", base));
        assert!(!log.already_sent("t1", base + 60), "换了时刻就是另一次提醒");
        assert!(!log.already_sent("t2", base), "另一个任务互不干扰");
    }

    #[test]
    fn old_reminder_file_is_treated_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");
        fs::write(&path, r#"{"1": {"day": "2026-12-08", "minute": 540}}"#).unwrap();

        let log = ReminderLog::load(path);

        assert!(!log.already_sent("1", 540), "旧格式没有绝对时刻，只能当没记过");
    }

    #[test]
    fn reminder_log_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");
        let at = Local::now().timestamp();

        let mut log = ReminderLog::load(path.clone());
        log.mark_sent("uuid-1", at);

        let again = ReminderLog::load(path);
        assert!(again.already_sent("uuid-1", at));
    }
}
