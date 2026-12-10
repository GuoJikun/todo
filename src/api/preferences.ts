import { invoke } from "@tauri-apps/api/core";

import { isTauriRuntime } from "./ipc";

/**
 * 偏好写盘。两个方向只有写，没有读。
 *
 * 读不走这里：偏好在建窗口之前就由 Rust 读好、注入 `window.__TODO_BOOT__`，
 * 前端第一帧同步就能拿到，没有异步等待。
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

/**
 * 保存行为偏好。三项一起提交，因为它们同属 `settings.json` 的 `behavior` 段，
 * 只传一项会让另外两项被默认值盖掉。
 *
 * 这里不吞错误：开机自启要写注册表，可能失败，调用方要把开关退回去。
 * 与外观不同——外观改坏了当场看得见，注册表写失败要等下次开机才知道。
 */
export async function saveBehavior(behavior: {
  autostart: boolean;
  closeToTray: boolean;
  startMinimized: boolean;
}): Promise<void> {
  if (!isTauriRuntime) return;
  await invoke("save_behavior", { behavior });
}
