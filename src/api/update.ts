import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * 应用更新：检查 / 下载 / 取消 / 安装，以及下载进度。
 *
 * 全部逻辑都在 Rust 侧（`src-tauri/src/update.rs`）：只有后端持有 `Update`
 * 句柄，才能边下边把进度推上来、并且在用户点「取消」时真的停下。
 * 这里只管把命令发出去，状态机在 `src/update/index.ts`。
 */

/** 与 `src-tauri/src/update.rs` 的 `UpdateInfo` 对应 */
export interface UpdateInfo {
  version: string;
  /** Release 正文渲染后的安全 HTML，直接 `v-html` */
  bodyHtml: string;
  /** 发布日期（RFC 3339），清单里没写时为 null */
  date: string | null;
}

/** 与 `update:progress` 事件负载对应 */
export interface UpdateProgress {
  received: number;
  total: number | null;
}

/** 当前运行的版本号，弹窗里展示 */
export async function appVersion(): Promise<string> {
  return getVersion();
}

/** 检查更新。没有新版本时返回 null */
export async function checkUpdate(): Promise<UpdateInfo | null> {
  return invoke<UpdateInfo | null>("check_update");
}

export async function downloadUpdate(): Promise<void> {
  await invoke<void>("download_update");
}

export async function cancelUpdateDownload(): Promise<void> {
  await invoke<void>("cancel_update_download");
}

export async function installUpdate(): Promise<void> {
  await invoke<void>("install_update");
}

/** 订阅下载进度。返回的函数用来取消订阅 */
export async function onUpdateProgress(
  handler: (progress: UpdateProgress) => void,
): Promise<UnlistenFn> {
  return listen<UpdateProgress>("update:progress", ({ payload }) => handler(payload));
}
