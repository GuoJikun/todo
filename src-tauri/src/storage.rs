use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::Timelike;
use serde_json::{Value, json};

use crate::model::{CURRENT_VERSION, Store};

/// 单个 JSON 文件的读写。
///
/// 两条硬规则：
/// 1. 写入必须原子——先写 `.tmp` 再 rename，避免断电/崩溃留下半个文件。
/// 2. 读取必须容错——文件坏了就备份走人，绝不能删数据，也不能让程序起不来。
pub struct Storage {
    path: PathBuf,
}

impl Storage {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// 读取任务库。永不失败：
    /// - 文件不存在 → 空库
    /// - 文件损坏 → 备份原文件，返回空库 + 一条给用户看的提示
    pub fn load(&self) -> (Store, Option<String>) {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == ErrorKind::NotFound => return (Store::default(), None),
            Err(err) => {
                return (
                    Store::default(),
                    Some(format!("读取任务文件失败：{err}")),
                );
            }
        };

        if raw.trim().is_empty() {
            return (Store::default(), None);
        }

        // 先按 Value 读一遍再迁移，而不是直接反序列化成 Store：v2 的 id 是数字、
        // 提醒是「当天第几分钟」，两者的类型和语义都变了，不先改一遍就是解析失败。
        let mut value: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(err) => return self.recover(err.to_string()),
        };

        // 记下旧的版本号：万一迁移出了岔子，用户得有一份原始文件可以退回去
        let before_version = value
            .get("version")
            .and_then(Value::as_u64)
            .unwrap_or(0);

        let migrated = migrate(&mut value);

        let mut store: Store = match serde_json::from_value(value) {
            Ok(store) => store,
            Err(err) => return self.recover(err.to_string()),
        };

        // 读进来先规范化：旧文件的 order 全是 0、可能还引用了不存在的列表，
        // 直接交给前端会让排序和归属出错。规范化只在内存里做，不回写，
        // 用户第一次改动时才落盘，避免每次启动都无谓写一次磁盘。
        store.normalize();

        // 迁移是例外：格式已经变了，不落盘就会每次启动都重算一遍，
        // 而且文件里永远留着看不懂的 v2 数据。只在真的改过时写一次。
        if migrated {
            // 先原样留一份旧文件。id 和提醒语义都换了，这是整个流程里唯一
            // 不可逆的一步，用户至少要能拿回原始数据。
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let backup = self
                .path
                .with_extension(format!("json.v{before_version}-{stamp}"));
            if let Err(err) = fs::copy(&self.path, &backup) {
                log::warn!("迁移前备份失败：{err}");
            }

            log::info!("任务文件已从 v{before_version} 迁移到 v{CURRENT_VERSION}");
            if let Err(err) = self.save(&store) {
                log::warn!("迁移后回写失败：{err:#}");
            }
        }

        (store, None)
    }

    /// 解析失败：把坏文件改名保留，起空库继续跑，并给出提示。
    fn recover(&self, err: String) -> (Store, Option<String>) {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let backup = self.path.with_extension(format!("json.corrupt-{stamp}"));
        let moved = fs::rename(&self.path, &backup).is_ok();

        let notice = if moved {
            format!(
                "任务文件无法解析（{err}），已备份为 {}，当前从空列表开始",
                backup.file_name().unwrap_or_default().to_string_lossy()
            )
        } else {
            format!("任务文件无法解析（{err}），且备份失败，请勿关闭程序以免覆盖")
        };

        (Store::default(), Some(notice))
    }

    /// 原子写入。临时文件与目标同目录，确保 rename 不跨分区。
    pub fn save(&self, store: &Store) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)
                .with_context(|| format!("创建目录失败：{}", dir.display()))?;
        }

        let json = serde_json::to_string_pretty(store).context("序列化任务失败")?;
        let tmp = self.path.with_extension("json.tmp");

        {
            let mut file = fs::File::create(&tmp)
                .with_context(|| format!("创建临时文件失败：{}", tmp.display()))?;
            file.write_all(json.as_bytes()).context("写入临时文件失败")?;
            file.write_all(b"\n").ok();
            file.sync_all().context("同步临时文件失败")?;
        }

        fs::rename(&tmp, &self.path)
            .with_context(|| format!("替换任务文件失败：{}", self.path.display()))?;

        Ok(())
    }
}

/// 把 v2 及更早的结构就地改成 v3，返回是否真的改过。
///
/// 两处变化都是「同一个字段换了类型」，只能靠值的形状判断，没有别的线索：
///
/// - `id`：数字 → 字符串。老的 `1` 变成 `"1"`，与 uuid 不会撞，也不依赖随机数。
/// - `remindAt`：0..1440 的分钟数 → 绝对 Unix 秒。旧语义是「每天这个时刻」，
///   所以同时补上 `repeat: "daily"`。锚定到今天的 0 点只是为了让时分落在本地
///   时区的正确位置上，日期本身对每日提醒没有意义。
fn migrate(root: &mut Value) -> bool {
    let Some(obj) = root.as_object_mut() else {
        return false;
    };

    let mut changed = false;
    let midnight = today_midnight();

    if let Some(tasks) = obj.get_mut("tasks").and_then(Value::as_array_mut) {
        for task in tasks.iter_mut() {
            let Some(map) = task.as_object_mut() else {
                continue;
            };

            // id：数字一律转字符串。不加版本判断——手工编辑过的文件也可能混进旧格式。
            let numeric_id = match map.get("id") {
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            };
            if let Some(text) = numeric_id {
                map.insert("id".into(), Value::String(text));
                changed = true;
            }

            // remindAt：只有整数才需要判断。新格式的时间戳都大于 10 亿，
            // 所以 0..1440 一定是旧的分钟制；介于两者之间的只可能是脏数据，清掉。
            let legacy_minute = match map.get("remindAt") {
                Some(Value::Number(n)) => n.as_i64().filter(|v| (0..1440).contains(v)),
                _ => None,
            };

            if let Some(minute) = legacy_minute {
                map.insert("remindAt".into(), json!(midnight + minute * 60));
                map.insert("repeat".into(), Value::String("daily".into()));
                changed = true;
            } else if let Some(Value::Number(n)) = map.get("remindAt")
                && n.as_i64().is_some_and(|v| v > 0 && v < 1_000_000_000)
            {
                // 既不是合法分钟也不是时间戳：留着会让调度器永远命中不了
                map.insert("remindAt".into(), Value::Null);
                changed = true;
            }
        }
    }

    let version = obj.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version != u64::from(CURRENT_VERSION) {
        obj.insert("version".into(), json!(CURRENT_VERSION));
        changed = true;
    }

    changed
}

/// 今天 00:00 的 Unix 秒（本地时区）。
fn today_midnight() -> i64 {
    let now = chrono::Local::now();
    now.timestamp() - i64::from(now.num_seconds_from_midnight())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Priority, Repeat, Task};

    fn sample_store() -> Store {
        let mut store = Store::default();
        store.tasks.push(Task {
            id: "uuid-1".into(),
            title: "写测试".into(),
            done: false,
            completed_at: None,
            created_at: 100,
            updated_at: 100,
            remind_at: None,
            repeat: Repeat::Once,
            priority: Priority::Normal,
            tags: Vec::new(),
            due_at: None,
            list_id: 0,
            order: 0,
        });
        store
    }

    #[test]
    fn load_missing_file_yields_empty_store_without_notice() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().join("tasks.json"));

        let (store, notice) = storage.load();

        assert!(store.tasks.is_empty());
        assert!(notice.is_none());
    }

    #[test]
    fn save_then_load_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().join("tasks.json"));
        let store = sample_store();

        storage.save(&store).unwrap();
        let (loaded, notice) = storage.load();

        assert!(notice.is_none());
        assert_eq!(loaded.tasks, store.tasks);
        assert_eq!(loaded.version, store.version);
    }

    #[test]
    fn save_creates_missing_parent_directory() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b").join("tasks.json");
        let storage = Storage::new(nested.clone());

        storage.save(&sample_store()).unwrap();

        assert!(nested.exists());
    }

    #[test]
    fn save_leaves_no_temp_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().join("tasks.json"));

        storage.save(&sample_store()).unwrap();

        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "残留临时文件：{leftovers:?}");
    }

    #[test]
    fn corrupted_file_is_backed_up_and_replaced_by_empty_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        fs::write(&path, "{ this is not json ][").unwrap();
        let storage = Storage::new(path.clone());

        let (store, notice) = storage.load();

        assert!(store.tasks.is_empty(), "损坏后应以空列表继续");
        let notice = notice.expect("必须给出提示");
        assert!(notice.contains("备份"), "提示应说明备份位置：{notice}");

        let backups: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains("corrupt-"))
            .collect();
        assert_eq!(backups.len(), 1, "原始文件应被保留为备份");
        assert!(!path.exists(), "坏文件应被移走，避免下次再撞上");
    }

    #[test]
    fn empty_file_is_treated_as_fresh_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        fs::write(&path, "   \n").unwrap();
        let storage = Storage::new(path);

        let (store, notice) = storage.load();

        assert!(store.tasks.is_empty());
        assert!(notice.is_none(), "空文件不算损坏，不该打扰用户");
    }

    #[test]
    fn v2_file_is_migrated_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        fs::write(
            &path,
            r#"{
                "version": 2,
                "nextId": 2,
                "nextListId": 1,
                "tasks": [{
                    "id": 1,
                    "title": "旧的每日提醒",
                    "done": false,
                    "createdAt": 100,
                    "updatedAt": 100,
                    "remindAt": 540,
                    "priority": "high",
                    "tags": ["工作"],
                    "listId": 0,
                    "order": 1
                }],
                "lists": []
            }"#,
        )
        .unwrap();
        let storage = Storage::new(path.clone());

        let (store, notice) = storage.load();

        assert!(notice.is_none(), "旧文件不该被当成损坏");
        let task = &store.tasks[0];
        assert_eq!(task.id, "1", "数字 id 应转成字符串");
        assert_eq!(task.repeat, Repeat::Daily, "旧的分钟制提醒是每日提醒");
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.title, "旧的每日提醒");

        let at = task.remind_at.expect("提醒不该丢");
        assert_eq!(at, today_midnight() + 540 * 60, "应锚定到今天的 09:00");

        // 迁移后要立刻回写，否则下次启动还得再迁一遍
        let raw = fs::read_to_string(&path).unwrap();
        let written: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(written["version"], json!(3));
        assert!(written["tasks"][0]["id"].is_string());

        // 原文件要留一份，退不回去的迁移没人敢用
        let backups: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".json.v2-"))
            .collect();
        assert_eq!(backups.len(), 1, "迁移前应备份原文件：{backups:?}");
    }

    #[test]
    fn out_of_range_legacy_reminder_is_dropped() {
        let mut value: Value = serde_json::from_str(
            r#"{"version":2,"tasks":[{"id":"a","title":"x","done":false,
                "createdAt":1,"updatedAt":1,"remindAt":5000}]}"#,
        )
        .unwrap();

        migrate(&mut value);

        assert_eq!(value["tasks"][0]["remindAt"], Value::Null);
    }

    #[test]
    fn v3_file_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        let storage = Storage::new(path.clone());
        storage.save(&sample_store()).unwrap();

        let before = fs::metadata(&path).unwrap().modified().unwrap();
        let (_store, notice) = storage.load();
        let after = fs::metadata(&path).unwrap().modified().unwrap();

        assert!(notice.is_none());
        assert_eq!(before, after, "已经是最新格式就不该再写盘");
    }
}
