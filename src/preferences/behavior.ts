import { reactive } from "vue";

import { isTauriRuntime } from "../api/ipc";
import { saveBehavior as persistBehavior } from "../api/preferences";

/**
 * 行为偏好：程序怎么跑，而不是长什么样。
 *
 * 三项都在 `settings.json` 的 `behavior` 段里，由 Rust 在建窗口之前读好、
 * 通过 `window.__TODO_BOOT__` 注入，所以设置页一打开就能显示当前值，
 * 不必等异步 invoke。
 *
 * 与 `theme.ts` 的区别在于「谁来兑现」：
 *
 * - 外观由前端自己兑现（改 `<html>` 的 data 属性即可），写盘失败只影响下次启动；
 * - 行为全由 Rust 兑现（注册表、关窗、建不建窗口），前端只负责表达意图。
 *
 * 所以这里**不保证**改动立即生效，下次触发相应时机才生效：
 * 「关闭窗口时」要等下一次点 X，「启动时最小化」要等下次启动。
 */

/** 与 Rust 侧 `settings::Behavior` 一一对应。落盘走 `api/preferences` */
export interface BehaviorPrefs {
  /** 开机自启。要写注册表，所以开发模式下这个开关是禁用的 */
  autostart: boolean;
  /** 点关闭时最小化到托盘，而不是退出进程 */
  closeToTray: boolean;
  /** 手动启动时直接进托盘 */
  startMinimized: boolean;
}

export const DEFAULT_BEHAVIOR: BehaviorPrefs = {
  // 默认开：此前所有版本都在启动时无条件注册过，升级上来的人注册表里本来
  // 就是开的。默认关会让开关显示「关」而实际还在自启。
  autostart: true,
  // 默认进托盘：定时提醒靠进程活着，随手关窗就退出会让提醒一起消失
  closeToTray: true,
  startMinimized: false,
};

/**
 * 开机自启这个开关的可用性。
 *
 * 它要写注册表，而 debug 构建的 exe 在 `target/debug` 下——注册进去只会变成
 * 一个开机就报错的启动项。Rust 在开发模式下干脆不碰，这里把开关禁用掉，
 * 免得用户点了没反应。
 *
 * `error` 单独放：注册表写失败时要把开关退回去并说明原因，不能像外观那样
 * 只留一条控制台痕迹——外观改坏了看得见，自启改坏了要等下一次开机才知道。
 */
export const autostartState = reactive({
  available: window.__TODO_BOOT__?.autostartAvailable ?? false,
  error: null as string | null,
});

/** 判不了就用默认值，和 Rust 侧 `#[serde(default)]` 的行为对齐 */
function normalize(raw: unknown): BehaviorPrefs {
  const value = (raw ?? {}) as Partial<BehaviorPrefs>;
  return {
    autostart:
      typeof value.autostart === "boolean" ? value.autostart : DEFAULT_BEHAVIOR.autostart,
    closeToTray:
      typeof value.closeToTray === "boolean"
        ? value.closeToTray
        : DEFAULT_BEHAVIOR.closeToTray,
    startMinimized:
      typeof value.startMinimized === "boolean"
        ? value.startMinimized
        : DEFAULT_BEHAVIOR.startMinimized,
  };
}

/** 全局单例，组件直接读 */
export const behavior = reactive<BehaviorPrefs>(
  normalize(window.__TODO_BOOT__?.behavior),
);

/**
 * 把三项一起提交。
 *
 * 只传一项会让另外两项被默认值盖掉——它们同属一个段，Rust 那边是整体替换。
 */
function persist(): void {
  // 浏览器里跑 dev 没有注册表和托盘，改内存就够了
  if (!isTauriRuntime) return;

  void persistBehavior({ ...behavior }).catch((err: unknown) => {
    console.warn("保存行为设置失败", err);
  });
}

/**
 * 开关开机自启。
 *
 * 失败要回退：显示「已开启」而实际没在自启，用户只会在某天发现程序没自己
 * 起来时才知道。所以这里不走 `persist()`，而是等结果再定。
 */
export async function setAutostart(enabled: boolean): Promise<void> {
  if (behavior.autostart === enabled) return;

  behavior.autostart = enabled;
  autostartState.error = null;

  if (!isTauriRuntime) return;

  try {
    await persistBehavior({ ...behavior });
  } catch (err) {
    behavior.autostart = !enabled;
    autostartState.error = err instanceof Error ? err.message : String(err);
  }
}

export function setCloseToTray(enabled: boolean): void {
  if (behavior.closeToTray === enabled) return;
  behavior.closeToTray = enabled;
  persist();
}

export function setStartMinimized(enabled: boolean): void {
  if (behavior.startMinimized === enabled) return;
  behavior.startMinimized = enabled;
  persist();
}
