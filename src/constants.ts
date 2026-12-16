/**
 * 界面与数据层的固定约定。
 *
 * 这些值同时被前端和 Rust 使用，改一处必须同步另一处，所以集中放一个文件，
 * 而不是散在各自的模块里——散着的时候最容易只改一边。
 */

/** 默认清单的保留 id，与 Rust 侧 `DEFAULT_LIST_ID` 一致 */
export const DEFAULT_LIST_ID = 0;

/** 侧边栏「全部任务」的虚拟列表 id，仅存在于前端 */
export const ALL_LISTS_ID = -1;

/** 侧边栏「今天」的虚拟视图 id，仅存在于前端；不按 listId 过滤，跨清单取任务 */
export const TODAY_VIEW_ID = -2;

/** 没有显式提醒时，截止日当天的默认提醒时刻（9:00），与 Rust 侧保持一致 */
export const DUE_REMINDER_MINUTE = 9 * 60;
