/**
 * 跨层共享的类型统一从这里出去。
 *
 * 用 barrel 而不是让各处去 `../types/task`：引用方不关心类型是怎么切的，
 * 只关心「这是共享类型」。以后再加 `types/preferences.ts` 之类，
 * 引用方一行都不用改。
 */
export type {
  Counts,
  Filter,
  LoadResult,
  Priority,
  Repeat,
  Snapshot,
  Task,
  TaskList,
} from "./task";
