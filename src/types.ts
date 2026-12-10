/** 与 Rust 侧 model::Priority 一一对应 */
export type Priority = "low" | "normal" | "high";

/** 提醒是否每天重复，与 Rust 侧 model::Repeat 一一对应 */
export type Repeat = "once" | "daily";

/** 与 Rust 侧 model::Task 一一对应（Rust 用 rename_all = "camelCase" 输出） */
export interface Task {
  /** 客户端生成的 uuid。不用自增数字，避免删任务后 id 被复用、撞上旧的提醒记录 */
  id: string;
  title: string;
  done: boolean;
  /** 完成时刻，Unix 秒。取消完成会清回 null */
  completedAt: number | null;
  /** Unix 秒 */
  createdAt: number;
  updatedAt: number;
  /**
   * 提醒时刻，绝对 Unix 秒。配合 repeat 解释：
   * - daily 只取时分，每天重复
   * - once 就是这个时刻，提醒过一次即作废
   */
  remindAt: number | null;
  repeat: Repeat;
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

/** 没有显式提醒时，截止日当天的默认提醒时刻（9:00），与 Rust 侧保持一致 */
export const DUE_REMINDER_MINUTE = 9 * 60;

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
