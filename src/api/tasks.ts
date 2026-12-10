import { invoke } from "@tauri-apps/api/core";

import type { LoadResult, Task, TaskList } from "../types";
import { isTauriRuntime } from "./ipc";
import { mockLoad, mockSave } from "./mock";

/** 启动时读一次。前端拿到后即成为状态的唯一来源（`commands::load_tasks`） */
export async function loadTasks(): Promise<LoadResult> {
  if (isTauriRuntime) {
    return invoke<LoadResult>("load_tasks");
  }
  return mockLoad();
}

/**
 * 全量覆盖保存。前端每次变更后调用一次。
 *
 * 用全量而非增量，是因为前端才是状态权威：任何增量协议都要处理
 * "前端改了但没存上"和"存了但前端回滚"两类不一致，全量没有这个问题。
 *
 * 任务和列表必须一起提交：两者有引用关系，分开存会出现任务指向不存在列表的中间态。
 */
export async function saveState(tasks: Task[], lists: TaskList[]): Promise<void> {
  if (isTauriRuntime) {
    await invoke("save_state", { tasks, lists });
    return;
  }
  await mockSave(tasks, lists);
}
