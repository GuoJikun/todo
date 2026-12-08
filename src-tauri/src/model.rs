use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize};

/// 数据格式版本。
///
/// v1 → v2：任务增加优先级 / 标签 / 截止日期 / 所属列表 / 手动顺序，并引入列表实体。
/// 所有新字段都带 `serde(default)`，v1 文件可以直接读，不需要单独的迁移步骤。
pub const CURRENT_VERSION: u32 = 2;

/// 一天的分钟数，提醒时刻用「当天第几分钟」表示
pub const MINUTES_PER_DAY: u16 = 1440;

/// 默认清单的保留 id。用户创建的列表从 1 开始。
pub const DEFAULT_LIST_ID: u64 = 0;

const MAX_TAGS: usize = 8;
const MAX_TAG_LEN: usize = 24;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

impl<'de> Deserialize<'de> for Priority {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // 手工改文件时把 "high" 写成 "hight" 之类，不该让整份数据解析失败
        // 而触发「损坏回退」。无法识别的一律当作普通优先级。
        let raw = serde_json::Value::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            Some("high") => Priority::High,
            Some("low") => Priority::Low,
            _ => Priority::Normal,
        })
    }
}

/// 字段显式为 null 时也接受，退回默认值。
///
/// 只用 `#[serde(default)]` 只能覆盖「字段缺失」的情况，写成 `"tags": null`
/// 仍然会让整个文件解析失败。
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub done: bool,
    /// Unix 秒
    pub created_at: i64,
    pub updated_at: i64,
    /// 每天的提醒时刻，0..1440，表示当天第几分钟。None 表示不提醒。
    #[serde(default)]
    pub remind_at: Option<u16>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default, deserialize_with = "null_as_default")]
    pub tags: Vec<String>,
    /// 截止日期，本地时区当天 00:00 的 Unix 秒。None 表示没有截止日期。
    #[serde(default)]
    pub due_at: Option<i64>,
    /// 所属列表 id。0 表示默认列表。
    #[serde(default)]
    pub list_id: u64,
    /// 手动排序权重，越大越靠前。新建任务取当前最大值 + 1。
    #[serde(default)]
    pub order: i64,
}

impl Task {
    /// 换算成 "HH:MM"，用于日志与调试
    pub fn remind_label(&self) -> Option<String> {
        let minute = self.remind_at?;
        Some(format!("{:02}:{:02}", minute / 60, minute % 60))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskList {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub version: u32,
    pub next_id: u64,
    #[serde(default)]
    pub next_list_id: u64,
    #[serde(default)]
    pub tasks: Vec<Task>,
    /// 用户创建的列表。默认列表不在这里，它是 id = 0 的虚拟列表。
    #[serde(default, deserialize_with = "null_as_default")]
    pub lists: Vec<TaskList>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            next_id: 1,
            next_list_id: 1,
            tasks: Vec::new(),
            lists: Vec::new(),
        }
    }
}

impl Store {
    /// 落盘前对前端送来的数据做一次兜底规范化。
    ///
    /// 前端已经校验过输入，这里再算一遍的理由是：文件可能被手工编辑过，
    /// 或者将来的其他写入方不一定守规矩。存储层不该相信调用者。
    ///
    /// 返回被丢弃的任务数量。
    pub fn normalize(&mut self) -> usize {
        // 列表必须先修，任务要拿修好的 id 集合判断归属是否有效
        let remapped = self.normalize_lists();

        let before = self.tasks.len();
        self.tasks.retain(|t| !t.title.trim().is_empty());

        let valid_lists: HashSet<u64> = self.lists.iter().map(|l| l.id).collect();

        for task in &mut self.tasks {
            let trimmed = task.title.trim();
            if trimmed.len() != task.title.len() {
                task.title = trimmed.to_string();
            }

            // 越界的提醒时间会让调度器永远命中不了，清掉比留个哑弹好
            if let Some(minute) = task.remind_at
                && minute >= MINUTES_PER_DAY
            {
                task.remind_at = None;
            }

            // 标签：去空白、去重复、限长限量，免得手工编辑留下的脏数据把界面撑坏
            task.tags = clean_tags(&task.tags);

            // 列表 id 被规范化重排过，先跟着迁移
            if let Some(new_id) = remapped.get(&task.list_id) {
                task.list_id = *new_id;
            }
            // 指向一个不存在的列表时回落到默认列表，而不是让任务从界面上消失
            if task.list_id != DEFAULT_LIST_ID && !valid_lists.contains(&task.list_id) {
                task.list_id = DEFAULT_LIST_ID;
            }
        }

        // 修复 id == 0 与重复 id：两者都会让前端的 :key 失效
        let mut max_id = self.tasks.iter().map(|t| t.id).max().unwrap_or(0);
        let mut seen = HashSet::new();
        for task in &mut self.tasks {
            if task.id == 0 || !seen.insert(task.id) {
                max_id += 1;
                task.id = max_id;
                seen.insert(max_id);
            }
        }

        self.seed_orders();
        self.next_id = max_id + 1;
        self.version = CURRENT_VERSION;

        before - self.tasks.len()
    }

    /// 修复列表本身，返回「旧 id → 新 id」的映射，供任务的 list_id 跟随迁移。
    fn normalize_lists(&mut self) -> HashMap<u64, u64> {
        self.lists.retain(|l| !l.name.trim().is_empty());

        for list in &mut self.lists {
            let trimmed = list.name.trim();
            if trimmed.len() != list.name.len() {
                list.name = trimmed.to_string();
            }
        }

        let mut remap = HashMap::new();
        let mut max_id = self.lists.iter().map(|l| l.id).max().unwrap_or(0);
        let mut seen = HashSet::new();

        for list in &mut self.lists {
            let old = list.id;
            let duplicate = !seen.insert(old);

            // 正常情况：id 合法且首次出现，原样保留
            if old != DEFAULT_LIST_ID && !duplicate {
                continue;
            }

            max_id += 1;
            list.id = max_id;
            seen.insert(max_id);

            // id 0 是默认列表的保留位，不是「某个用户列表的旧 id」，
            // 引用它的任务本就该留在默认列表，不能跟着迁走。
            if old != DEFAULT_LIST_ID {
                remap.insert(old, max_id);
            }
        }

        // 只有旧 id 彻底消失时才迁移任务引用；若仍有列表占着这个 id，
        // 任务应继续指向它，而不是被带到那个被改号的兄弟列表上。
        let survivors: HashSet<u64> = self.lists.iter().map(|l| l.id).collect();
        remap.retain(|old, _| !survivors.contains(old));

        self.next_list_id = max_id + 1;
        remap
    }

    /// 给还没有顺序的任务按创建时间铺开 order。
    ///
    /// 旧文件没有 order 字段，读进来全是 0。若直接按 order 排序，顺序会整个乱掉。
    /// 这里按 createdAt 升序赋递增的 order，让「新建的在上」这个原有行为保持不变。
    fn seed_orders(&mut self) {
        if self.tasks.len() < 2 || self.tasks.iter().any(|t| t.order != 0) {
            return;
        }

        let mut indices: Vec<usize> = (0..self.tasks.len()).collect();
        indices.sort_by_key(|&i| (self.tasks[i].created_at, self.tasks[i].id));

        for (rank, &i) in indices.iter().enumerate() {
            self.tasks[i].order = rank as i64;
        }
    }
}

fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    for tag in tags {
        let trimmed = tag.trim().trim_start_matches('#').trim();
        if trimmed.is_empty() {
            continue;
        }

        let limited: String = trimmed.chars().take(MAX_TAG_LEN).collect();
        let lowered = limited.to_lowercase();
        if out.iter().any(|keep| keep.to_lowercase() == lowered) {
            continue;
        }

        out.push(limited);
        if out.len() >= MAX_TAGS {
            break;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: u64, title: &str, ts: i64) -> Task {
        Task {
            id,
            title: title.to_string(),
            done: false,
            created_at: ts,
            updated_at: ts,
            remind_at: None,
            priority: Priority::Normal,
            tags: Vec::new(),
            due_at: None,
            list_id: DEFAULT_LIST_ID,
            order: 0,
        }
    }

    fn store_with(titles: &[(&str, i64)]) -> Store {
        let mut store = Store::default();
        for (title, ts) in titles {
            let id = store.next_id;
            store.next_id += 1;
            store.tasks.push(task(id, title, *ts));
        }
        store
    }

    #[test]
    fn normalize_drops_blank_titles() {
        let mut store = store_with(&[("正常", 1), ("   ", 2), ("", 3)]);
        assert_eq!(store.normalize(), 2);
        assert_eq!(store.tasks.len(), 1);
        assert_eq!(store.tasks[0].title, "正常");
    }

    #[test]
    fn normalize_trims_title_whitespace() {
        let mut store = store_with(&[("  写测试  ", 1)]);
        store.normalize();
        assert_eq!(store.tasks[0].title, "写测试");
    }

    #[test]
    fn normalize_repairs_duplicate_and_zero_ids() {
        let mut store = Store {
            tasks: vec![task(7, "a", 1), task(7, "b", 2), task(0, "c", 3)],
            ..Default::default()
        };

        store.normalize();

        let ids: Vec<u64> = store.tasks.iter().map(|t| t.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "id 必须互不相同");
        assert!(ids.iter().all(|id| *id != 0), "id 不能为 0");
        assert_eq!(store.next_id, ids.iter().copied().max().unwrap() + 1);
    }

    #[test]
    fn normalize_keeps_next_id_ahead_of_max() {
        let mut store = store_with(&[("a", 1), ("b", 2)]);
        store.next_id = 99;
        store.normalize();
        assert_eq!(store.next_id, 3, "next_id 应重算为 max_id + 1");
    }

    #[test]
    fn normalize_clears_out_of_range_reminder() {
        let mut store = store_with(&[("越界", 1), ("正常", 2), ("午夜", 3)]);
        store.tasks[0].remind_at = Some(1440);
        store.tasks[1].remind_at = Some(539);
        store.tasks[2].remind_at = Some(0);

        store.normalize();

        assert_eq!(store.tasks[0].remind_at, None, "1440 越界应被清空");
        assert_eq!(store.tasks[1].remind_at, Some(539), "合法值不该被动");
        assert_eq!(store.tasks[2].remind_at, Some(0), "午夜的 0 分是合法的");
    }

    #[test]
    fn legacy_json_without_new_fields_still_parses() {
        // 模拟 v1 写出的文件：只有五个基础字段
        let raw = r#"{
            "version": 1,
            "nextId": 2,
            "tasks": [{
                "id": 1,
                "title": "旧任务",
                "done": false,
                "createdAt": 100,
                "updatedAt": 100
            }]
        }"#;

        let store: Store = serde_json::from_str(raw).expect("v1 文件必须能读");

        assert_eq!(store.tasks.len(), 1);
        let t = &store.tasks[0];
        assert_eq!(t.title, "旧任务");
        assert_eq!(t.remind_at, None);
        assert_eq!(t.priority, Priority::Normal);
        assert!(t.tags.is_empty());
        assert_eq!(t.due_at, None);
        assert_eq!(t.list_id, DEFAULT_LIST_ID);
        assert!(store.lists.is_empty());
    }

    #[test]
    fn explicit_null_tags_does_not_fail_parsing() {
        let raw = r#"{
            "version": 2,
            "nextId": 2,
            "tasks": [{
                "id": 1, "title": "x", "done": false,
                "createdAt": 1, "updatedAt": 1,
                "tags": null, "priority": null
            }],
            "lists": null
        }"#;

        let store: Store = serde_json::from_str(raw).expect("null 不该让整份文件报废");
        assert!(store.tasks[0].tags.is_empty());
        assert_eq!(store.tasks[0].priority, Priority::Normal);
        assert!(store.lists.is_empty());
    }

    #[test]
    fn unknown_priority_falls_back_to_normal() {
        let raw = r#"{
            "id": 1, "title": "x", "done": false,
            "createdAt": 1, "updatedAt": 1,
            "priority": "urgent!!"
        }"#;

        let parsed: Task = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.priority, Priority::Normal);
    }

    #[test]
    fn tags_are_cleaned_and_deduped() {
        let mut store = store_with(&[("带标签", 1)]);
        store.tasks[0].tags = vec![
            "  工作  ".into(),
            "#工作".into(),
            "".into(),
            "   ".into(),
            "工作".into(),
            "生活".into(),
        ];

        store.normalize();

        assert_eq!(store.tasks[0].tags, vec!["工作".to_string(), "生活".to_string()]);
    }

    #[test]
    fn orphan_list_id_falls_back_to_default() {
        let mut store = store_with(&[("孤儿", 1)]);
        store.tasks[0].list_id = 99; // 没有任何列表是这个 id

        store.normalize();

        assert_eq!(store.tasks[0].list_id, DEFAULT_LIST_ID, "不该让任务从界面上消失");
    }

    #[test]
    fn list_with_zero_or_duplicate_id_is_remapped_and_tasks_follow() {
        let mut store = store_with(&[("a", 1)]);
        store.lists = vec![
            TaskList { id: 0, name: "占用了保留位".into(), created_at: 1 },
            TaskList { id: 5, name: "正常".into(), created_at: 2 },
            TaskList { id: 5, name: "重复".into(), created_at: 3 },
        ];
        store.tasks[0].list_id = 5;

        store.normalize();

        let ids: Vec<u64> = store.lists.iter().map(|l| l.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|id| *id != DEFAULT_LIST_ID), "用户列表不能占用 id 0");
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "列表 id 必须唯一");
        assert_eq!(store.tasks[0].list_id, 5, "引用未被改动的列表，归属应保留");
    }

    #[test]
    fn legacy_tasks_get_orders_by_creation_time() {
        // 三条旧任务，order 全为 0
        let mut store = store_with(&[("最早", 100), ("中间", 200), ("最新", 300)]);

        store.normalize();

        let early = store.tasks.iter().find(|t| t.title == "最早").unwrap();
        let middle = store.tasks.iter().find(|t| t.title == "中间").unwrap();
        let late = store.tasks.iter().find(|t| t.title == "最新").unwrap();

        assert!(late.order > middle.order);
        assert!(middle.order > early.order);
    }

    #[test]
    fn existing_orders_are_not_overwritten() {
        let mut store = store_with(&[("a", 100), ("b", 200)]);
        store.tasks[0].order = 42;
        store.tasks[1].order = 7;

        store.normalize();

        assert_eq!(store.tasks[0].order, 42);
        assert_eq!(store.tasks[1].order, 7);
    }

    #[test]
    fn task_serializes_to_camel_case() {
        let mut item = task(1, "测试", 100);
        item.remind_at = Some(540);
        item.tags = vec!["工作".into()];
        item.list_id = 3;

        let json = serde_json::to_string(&item).unwrap();

        assert!(json.contains("\"createdAt\""));
        assert!(json.contains("\"remindAt\":540"));
        assert!(json.contains("\"listId\":3"));
        assert!(json.contains("\"priority\":\"normal\""));
        assert!(!json.contains("created_at"));
        assert!(!json.contains("list_id"));
    }

    #[test]
    fn store_roundtrips_through_json() {
        let mut store = store_with(&[("a", 1), ("b", 2)]);
        store.tasks[0].remind_at = Some(480);
        store.tasks[0].priority = Priority::High;
        store.tasks[0].due_at = Some(1_800_000_000);
        store.lists = vec![TaskList { id: 1, name: "工作".into(), created_at: 1 }];

        let json = serde_json::to_string(&store).unwrap();
        let back: Store = serde_json::from_str(&json).unwrap();

        assert_eq!(back.tasks, store.tasks);
        assert_eq!(back.lists, store.lists);
        assert_eq!(back.tasks[0].priority, Priority::High);
        assert_eq!(back.tasks[0].due_at, Some(1_800_000_000));
    }

    #[test]
    fn remind_label_pads_correctly() {
        let mut item = task(1, "x", 1);
        assert_eq!(item.remind_label(), None);
        item.remind_at = Some(9 * 60 + 5);
        assert_eq!(item.remind_label().as_deref(), Some("09:05"));
        item.remind_at = Some(0);
        assert_eq!(item.remind_label().as_deref(), Some("00:00"));
    }
}
