import { invoke } from "@tauri-apps/api/core";

import type { LoadResult, Task, TaskList } from "./types";

/**
 * 这一层是前端与 Rust 之间唯一的边界。
 *
 * 在纯浏览器里跑 `pnpm dev` 时没有 Tauri 运行时，invoke 会直接抛错，
 * 所以这里探测一次并降级到内存实现——调样式不必每次都等 Rust 编译。
 */
export const isTauriRuntime =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const wait = (ms = 120) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const now = () => Math.floor(Date.now() / 1000);

/** 本地时区某天的 00:00，返回 Unix 秒 */
export const startOfDay = (offsetDays = 0): number => {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  d.setDate(d.getDate() + offsetDays);
  return Math.floor(d.getTime() / 1000);
};

let memoryLists: TaskList[] = [
  { id: 1, name: "工作", createdAt: now() - 7200 },
  { id: 2, name: "家里", createdAt: now() - 7100 },
];

let memoryTasks: Task[] = [
  {
    id: "mock-4",
    title: "写一版周报，重点说明提醒功能的取舍",
    done: false,
    completedAt: null,
    createdAt: now() - 30,
    updatedAt: now() - 30,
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
    createdAt: now() - 60,
    updatedAt: now() - 60,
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
    createdAt: now() - 600,
    updatedAt: now() - 600,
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
    completedAt: now() - 3500,
    createdAt: now() - 3600,
    updatedAt: now() - 3600,
    remindAt: null,
    repeat: "once",
    priority: "normal",
    tags: ["开发"],
    dueAt: null,
    listId: 0,
    order: 1,
  },
];

export async function loadTasks(): Promise<LoadResult> {
  if (isTauriRuntime) {
    return invoke<LoadResult>("load_tasks");
  }

  await wait();
  return {
    tasks: clone(memoryTasks),
    lists: clone(memoryLists),
    notice: null,
  };
}

export async function saveState(tasks: Task[], lists: TaskList[]): Promise<void> {
  if (isTauriRuntime) {
    await invoke("save_state", { tasks, lists });
    return;
  }

  await wait(30);
  memoryTasks = clone(tasks);
  memoryLists = clone(lists);
}

/** 深拷贝。不依赖 structuredClone，避免遇到 reactive proxy 时抛错 */
const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

// ------------------------------------------------------------------ 外观偏好

/**
 * 把外观偏好写进安装目录根下的 `settings.json`。
 *
 * 读不走这里：偏好由 Rust 在建窗口前读好、注入 `window.__TODO_BOOT__`，
 * 前端第一帧就能拿到，没有异步等待。这个方向只有写。
 */
export async function saveAppearance(appearance: {
  theme: string;
  mode: string;
  material: boolean;
  translucent: boolean;
}): Promise<void> {
  if (!isTauriRuntime) return;
  await invoke("save_appearance", { appearance });
}

// ------------------------------------------------------------------ 行为偏好

/** 与 Rust 侧 `settings::Behavior` 一一对应 */
export interface BehaviorPrefs {
  /** 开机自启。要写注册表，所以开发模式下这个开关是禁用的 */
  autostart: boolean;
  /** 点关闭时最小化到托盘，而不是退出进程 */
  closeToTray: boolean;
  /** 手动启动时直接进托盘 */
  startMinimized: boolean;
}

/**
 * 保存行为偏好。
 *
 * 三项一起提交，因为它们同属 `settings.json` 的 `behavior` 段——只传一项
 * 会让另外两项被默认值盖掉。
 *
 * 这里不吞错误：开机自启写注册表可能失败，调用方要把开关退回去。
 * 与外观那边「失败只记日志」不同，外观是即时可见的，注册表不是。
 */
export async function saveBehavior(behavior: BehaviorPrefs): Promise<void> {
  if (!isTauriRuntime) return;
  await invoke("save_behavior", { behavior });
}

// ------------------------------------------------------------------ 窗口背衬

/** 当前系统是否支持 Mica。浏览器里跑 dev 时恒为 false */
export async function windowMaterialSupported(): Promise<boolean> {
  if (!isTauriRuntime) return false;
  return invoke<boolean>("window_material_supported");
}

/**
 * 设置窗口背衬，返回操作后 Mica 是否真的生效。
 *
 * 材质与纯透明一次提交：两者都在决定 WebView2 的底色，分成两次调用会
 * 互相覆盖。`dark` 不能省——Mica 的深浅由窗口的 immersive dark mode 决定，
 * 窗口默认跟的是系统主题，不是应用内的选择。
 */
export async function setWindowBackdrop(
  material: boolean,
  translucent: boolean,
  dark: boolean,
): Promise<boolean> {
  if (!isTauriRuntime) return false;
  return invoke<boolean>("set_window_backdrop", { material, translucent, dark });
}
