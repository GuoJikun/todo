import type { LoadResult, Task, TaskList } from "../types";
import { startOfDay, nowSecs } from "../utils/time";
import { clone, wait } from "./ipc";

/**
 * 浏览器里跑 `pnpm dev` 时的内存实现。
 *
 * 只服务任务数据那条路——外观、行为、更新这些都要真的窗口或注册表，
 * 在浏览器里没有意义，各自的模块直接跳过。
 *
 * 种子数据刻意留了几个有代表性的形状：有标签、有过期截止日、有每日提醒、
 * 有已完成项。调样式时一眼能看到各种状态的渲染结果，不必先手工造数据。
 */

let memoryLists: TaskList[] = [
  { id: 1, name: "工作", createdAt: nowSecs() - 7200 },
  { id: 2, name: "家里", createdAt: nowSecs() - 7100 },
];

let memoryTasks: Task[] = [
  {
    id: "mock-4",
    title: "写一版周报，重点说明提醒功能的取舍",
    done: false,
    completedAt: null,
    createdAt: nowSecs() - 30,
    updatedAt: nowSecs() - 30,
    remindAt: null,
    repeat: "once",
    priority: "high",
    tags: ["工作", "写作"],
    dueAt: startOfDay(1),
    listId: 1,
    order: 4,
  },
  {
    id: "mock-3",
    title: "把界面接上真实存储",
    done: false,
    completedAt: null,
    createdAt: nowSecs() - 60,
    updatedAt: nowSecs() - 60,
    remindAt: null,
    repeat: "once",
    priority: "normal",
    tags: ["开发"],
    dueAt: null,
    listId: 1,
    order: 3,
  },
  {
    id: "mock-2",
    title: "补上 JSON 损坏时的回退测试",
    done: false,
    completedAt: null,
    createdAt: nowSecs() - 600,
    updatedAt: nowSecs() - 600,
    remindAt: startOfDay(0) + 9 * 3600,
    repeat: "daily",
    priority: "low",
    tags: [],
    dueAt: startOfDay(-1),
    listId: 0,
    order: 2,
  },
  {
    id: "mock-1",
    title: "跑通 Tauri 窗口",
    done: true,
    completedAt: nowSecs() - 3500,
    createdAt: nowSecs() - 3600,
    updatedAt: nowSecs() - 3600,
    remindAt: null,
    repeat: "once",
    priority: "normal",
    tags: ["开发"],
    dueAt: null,
    listId: 0,
    order: 1,
  },
];

export async function mockLoad(): Promise<LoadResult> {
  await wait();
  return {
    tasks: clone(memoryTasks),
    lists: clone(memoryLists),
    notice: null,
  };
}

export async function mockSave(tasks: Task[], lists: TaskList[]): Promise<void> {
  await wait(30);
  memoryTasks = clone(tasks);
  memoryLists = clone(lists);
}
