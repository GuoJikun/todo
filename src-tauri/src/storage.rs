use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::model::Store;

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

        match serde_json::from_str::<Store>(&raw) {
            // 读进来先规范化：旧文件的 order 全是 0、可能还引用了不存在的列表，
            // 直接交给前端会让排序和归属出错。规范化只在内存里做，不回写，
            // 用户第一次改动时才落盘，避免每次启动都无谓写一次磁盘。
            Ok(mut store) => {
                store.normalize();
                (store, None)
            }
            Err(err) => {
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
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Priority, Task};

    fn sample_store() -> Store {
        let mut store = Store::default();
        store.tasks.push(Task {
            id: 1,
            title: "写测试".into(),
            done: false,
            created_at: 100,
            updated_at: 100,
            remind_at: None,
            priority: Priority::Normal,
            tags: Vec::new(),
            due_at: None,
            list_id: 0,
            order: 0,
        });
        store.next_id = 2;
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
        assert_eq!(loaded.next_id, store.next_id);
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
}
