/** 与 Rust 侧 model::Priority 一一对应 */
export type Priority = "low" | "normal" | "high";

/** 与 Rust 侧 model::Task 一一对应（Rust 用 rename_all = "camelCase" 输出） */
export interface Task {
  id: number;
  title: string;
  done: boolean;
  /** Unix 秒 */
  createdAt: number;
  updatedAt: number;
  /** 每天的提醒时刻，当天第几分钟（0..1439）。null 表示不提醒 */
  remindAt: number | null;
  priority: Priority;
  tags: string[];
  /** 截止日期，本地当天 00:00 的 Unix 秒。null 表示没有 */
  dueAt: number | null;
  /** 所属列表 id，0 表示默认清单 */
  listId: number;
  /** 手动排序权重，越大越靠前 */
  order: number;
}

/** 与 Rust 侧 model::TaskList 一一对应 */
export interface TaskList {
  id: number;
  name: string;
  createdAt: number;
}

/** 默认清单的保留 id，与 Rust 侧 DEFAULT_LIST_ID 一致 */
export const DEFAULT_LIST_ID = 0;

/** 侧边栏「全部任务」的虚拟列表 id，仅存在于前端 */
export const ALL_LISTS_ID = -1;

export type Filter = "all" | "active" | "done";

export interface Counts {
  all: number;
  active: number;
  done: number;
}

/** 与 Rust 侧 LoadResult 对应 */
export interface LoadResult {
  tasks: Task[];
  lists: TaskList[];
  notice: string | null;
}

/** 落盘快照。任务和列表必须一起提交，否则会出现指向不存在列表的中间态 */
export interface Snapshot {
  tasks: Task[];
  lists: TaskList[];
}
