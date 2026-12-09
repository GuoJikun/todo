import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";

import { isTauriRuntime } from "./api";

/**
 * 「检查更新」的状态与 IPC。
 *
 * 只碰 Tauri API 和响应式状态，不做任何渲染决定——弹窗组件读这里的 `update`，
 * 所有写操作都走本文件的函数。
 *
 * 状态机：idle → checking → [up-to-date | available | error]
 *        available → downloading → [ready | available(取消) | error]
 *        ready → install（Windows 上点完进程就退出了）
 *
 * 下载与安装都在 Rust 侧（`src-tauri/src/update.rs`）：只有后端持有 `Update`
 * 句柄，才能边下边把进度推给弹窗、并且在用户点「取消」时真的停下。
 */
export type UpdatePhase =
  | "idle"
  | "checking"
  | "up-to-date"
  | "available"
  | "downloading"
  | "ready"
  | "error";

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

interface UpdateErrorPayload {
  code?: string;
  message?: string;
}

export const update = reactive({
  /** 弹窗是否展开 */
  open: false,
  phase: "idle" as UpdatePhase,
  info: null as UpdateInfo | null,
  error: "",
  received: 0,
  total: null as number | null,
  /** 当前运行的版本，弹窗里展示；取不到时留空由组件兜底 */
  version: "",
  /** 浏览器里跑 `pnpm dev` 没有 Tauri 运行时，界面据此提示 */
  supported: isTauriRuntime,
});

let initialized = false;

/**
 * 取当前版本并订阅下载进度。只做一次，安排在 Vue 挂载之前。
 *
 * 失败不抛：没有 Tauri 运行时（浏览器预览）和拿不到版本号都不该影响主界面。
 */
export async function initUpdate(): Promise<void> {
  if (initialized) return;
  initialized = true;
  if (!isTauriRuntime) return;

  try {
    update.version = await getVersion();
  } catch {
    // 版本号只是展示用，取不到就让弹窗留空
  }

  try {
    await listen<UpdateProgress>("update:progress", ({ payload }) => {
      update.received = payload.received;
      update.total = payload.total;
    });
  } catch {
    // 同样只是进度条，订阅失败时下载本身仍然可用
  }
}

/** 打开弹窗并立即检查。 */
export function openUpdateDialog(): void {
  update.open = true;
  void check();
}

/** 关掉弹窗。下载中关窗等同于取消，否则后端会继续拉完整个安装包。 */
export function closeUpdateDialog(): void {
  if (update.phase === "downloading") void cancelDownload();
  update.open = false;
}

export async function check(): Promise<void> {
  if (!update.supported) {
    update.phase = "error";
    update.error = "浏览器预览里没有更新功能，用 pnpm tauri dev 启动才能检查";
    return;
  }

  update.phase = "checking";
  update.error = "";
  update.info = null;
  update.received = 0;
  update.total = null;

  try {
    const info = await invoke<UpdateInfo | null>("check_update");
    if (info) {
      update.info = info;
      update.phase = "available";
    } else {
      update.phase = "up-to-date";
    }
  } catch (error) {
    update.error = normalizeError(error).message;
    update.phase = "error";
  }
}

export async function download(): Promise<void> {
  update.phase = "downloading";
  update.received = 0;
  update.total = null;

  try {
    await invoke<void>("download_update");
    // 下载期间用户可能已经点了取消并重新检查，这时旧请求的回包不该改状态
    if (update.phase === "downloading") update.phase = "ready";
  } catch (error) {
    if (update.phase !== "downloading") return;
    const failure = normalizeError(error);
    // 取消是用户主动的，退回「发现新版本」而不是报错
    if (failure.code === "update_cancelled") {
      update.phase = "available";
    } else {
      update.error = failure.message;
      update.phase = "error";
    }
  }
}

export async function cancelDownload(): Promise<void> {
  try {
    await invoke<void>("cancel_update_download");
  } catch {
    // 取消失败时下载命令会自行收尾，这里不用再翻状态
  }
}

export async function install(): Promise<void> {
  try {
    await invoke<void>("install_update");
  } catch (error) {
    update.error = normalizeError(error).message;
    update.phase = "error";
  }
}

/** 进度百分比。拿不到总量时返回 0，弹窗改显示已下载量 */
export function progressPercent(received: number, total: number | null): number {
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.round((received / total) * 100));
}

/** 字节数写成 MB，保留一位小数 */
export function formatBytes(bytes: number): string {
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/**
 * 命令错误统一成 `{ code, message }`。
 *
 * Rust 侧的错误本来就是这个形状（`UpdateError`），但 invoke 反序列化失败、
 * 命令不存在时会抛普通字符串，这里一起兜住，免得 `undefined.message`。
 */
function normalizeError(error: unknown): { code: string; message: string } {
  if (typeof error === "object" && error !== null) {
    const payload = error as UpdateErrorPayload;
    return {
      code: typeof payload.code === "string" ? payload.code : "unknown",
      message: typeof payload.message === "string" ? payload.message : String(error),
    };
  }
  return { code: "unknown", message: String(error) };
}
