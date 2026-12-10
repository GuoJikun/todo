import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";

import { isTauriRuntime } from "../api/ipc";
import { saveAppearance as persistAppearance } from "../api/preferences";

/** 系统明暗变化的事件名。与 `src-tauri/src/sys_theme.rs` 里的 `EVENT` 一致 */
const SYSTEM_THEME_EVENT = "system-theme";

/**
 * 外观偏好：一套主题色 + 一种明暗模式 + 是否启用 Mica。
 *
 * 存哪儿，以及为什么不放 localStorage：
 *
 * 1. 落盘在安装目录根下的 `settings.json`（由 Rust 持有）。整个安装目录
 *    拷走即用，不必再单独备份 WebView2 里那份 localStorage。
 * 2. 首屏必须同步生效。Rust 在建窗口前把文件读好，用 initialization_script
 *    注入 `window.__TODO_BOOT__`；index.html 的内联脚本在样式生效前就能读到，
 *    所以第一帧就是对的颜色，不会先按默认色画一帧再跳。
 *
 * 走文件唯一的代价是「Rust 必须先读」，但这条在窗口创建之前就完成了，
 * 恰好比异步 invoke 更早。localStorage 只在浏览器里跑 `pnpm dev`
 * 以及迁移老版本数据时还会碰到。
 */
export type ThemeId = "forest" | "indigo" | "ocean" | "violet" | "amber" | "rose";
export type ModePref = "auto" | "light" | "dark";
export type ResolvedMode = "light" | "dark";

export interface ThemeDef {
  id: ThemeId;
  name: string;
  /** oklch 色相，0..360 */
  hue: number;
  /** oklch 色度。越大越鲜艳 */
  chroma: number;
  /** 一句话说明，浮层里做 title 提示 */
  hint: string;
}

/**
 * 主题只定义「色相 + 色度」两个数，其余色阶全部由 CSS 里的 oklch() 派生。
 * 这样加一套主题不用手写十几个色值，也不会出现某个控件漏改还是旧颜色。
 */
export const THEMES: readonly ThemeDef[] = [
  { id: "forest", name: "森林", hue: 160, chroma: 0.095, hint: "当前的绿" },
  { id: "indigo", name: "靛蓝", hue: 277, chroma: 0.125, hint: "与应用图标一致" },
  { id: "ocean", name: "海蓝", hue: 235, chroma: 0.115, hint: "沉静偏冷" },
  { id: "violet", name: "紫罗兰", hue: 305, chroma: 0.115, hint: "偏冷的紫" },
  { id: "amber", name: "琥珀", hue: 60, chroma: 0.115, hint: "暖调" },
  { id: "rose", name: "玫瑰", hue: 15, chroma: 0.125, hint: "克制的红" },
];

export const MODES: readonly { id: ModePref; label: string }[] = [
  { id: "light", label: "浅色" },
  { id: "dark", label: "深色" },
  { id: "auto", label: "跟随系统" },
];

export const DEFAULT_THEME: ThemeId = "forest";
export const DEFAULT_MODE: ModePref = "auto";

/**
 * Mica 默认开。它是 Win11 的系统级外观，开着最贴合系统；
 * 关掉的多是「觉得太透」的场景，属于少数，所以默认值不折腾。
 */
export const DEFAULT_MATERIAL = true;

/**
 * 毛玻璃（Acrylic）默认关。
 *
 * 背后是糊过的一片，比纯透明好读，但代价是整窗都在跟桌面混合，
 * 长段落和低对比度壁纸下仍然会累。所以不默认开，由用户自己选。
 */
export const DEFAULT_TRANSLUCENT = false;

/** 老版本的键。现在只用于浏览器 dev 和一次性迁移，见文件顶部说明 */
const STORAGE_KEY = "todo.appearance";

export interface Appearance {
  theme: ThemeId;
  mode: ModePref;
  /** 是否启用 Windows 11 的 Mica 窗口材质。系统不支持时会被前端改成 false */
  material: boolean;
  /**
   * 没有材质时是否仍让窗口透出桌面，并带模糊（DWM 的 Acrylic）。
   *
   * 和 `material` 互不替代：材质要 Win11 22H2（21H2 走未公开接口），
   * Acrylic 在 Win10 1809 起就有，走的是另一套接口。材质生效时以材质为准。
   */
  translucent: boolean;
}

const DEFAULTS: Appearance = {
  theme: DEFAULT_THEME,
  mode: DEFAULT_MODE,
  material: DEFAULT_MATERIAL,
  translucent: DEFAULT_TRANSLUCENT,
};

const isThemeId = (value: unknown): value is ThemeId =>
  THEMES.some((theme) => theme.id === value);

const isMode = (value: unknown): value is ModePref =>
  value === "light" || value === "dark" || value === "auto";

/**
 * 把任意来源的值归一成可用偏好。
 *
 * 文件是给人看的，手改坏一个字段很常见；不能因为写错一个主题名就让整个
 * 外观失效。判不了的就退回默认，认得的部分保留。
 */
function normalize(raw: unknown): Appearance {
  const value = (raw ?? {}) as Partial<Appearance>;
  return {
    theme: isThemeId(value.theme) ? value.theme : DEFAULT_THEME,
    mode: isMode(value.mode) ? value.mode : DEFAULT_MODE,
    material:
      typeof value.material === "boolean" ? value.material : DEFAULT_MATERIAL,
    translucent:
      typeof value.translucent === "boolean"
        ? value.translucent
        : DEFAULT_TRANSLUCENT,
  };
}

function fromStorage(): Appearance | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    return raw ? normalize(JSON.parse(raw)) : null;
  } catch {
    return null;
  }
}

/**
 * 读偏好。判断顺序必须与 index.html 的内联脚本严格一致，否则首帧和挂载后
 * 的颜色会对不上，表现为「启动闪一下」。
 */
export function readAppearance(): Appearance {
  const boot = window.__TODO_BOOT__;

  // settings.json 这次才刚生成：老用户升级上来时，localStorage 里的值才是
  // 他真选过的，先用它，migrateLegacyAppearance 随后会把它落进文件。
  if (boot?.freshAppearance) {
    return fromStorage() ?? normalize(boot.appearance);
  }

  if (boot?.appearance) return normalize(boot.appearance);

  // 浏览器里直接跑 `pnpm dev` 没有 Rust 注入，只能退回 localStorage
  return fromStorage() ?? { ...DEFAULTS };
}

/**
 * 保存偏好。
 *
 * 失败不回滚界面：外观已经即时生效了，回滚反而像「点了没反应」。这里只留
 * 一条控制台痕迹，下一次改动会再试一遍。
 */
function saveAppearance(value: Appearance): void {
  const snapshot: Appearance = { ...value };

  if (!isTauriRuntime) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
    } catch {
      // 无痕模式或配额满时写不进去，当次仍然生效
    }
    return;
  }

  void persistAppearance(snapshot).catch((err: unknown) => {
    console.warn("保存外观设置失败", err);
  });
}

const prefersDark = () =>
  typeof window !== "undefined" &&
  window.matchMedia("(prefers-color-scheme: dark)").matches;

/**
 * 系统明暗，自己持有。
 *
 * 不用 WebView 的 `prefers-color-scheme`：那个值最终来自 WebView2 的
 * `PreferredColorScheme`，wry 会跟着 tao 的主题变化去设它。窗口只要被显式设过
 * 一次主题，它就被钉成具体值，"跟随系统"从此点了没反应——这正是之前的坑。
 *
 * 现在由 Rust 读注册表：开机注入 `__TODO_BOOT__.systemDark` 给首帧用，
 * 之后系统切换时推 `system-theme` 事件（见 `src-tauri/src/sys_theme.rs`）。
 * 媒体查询只剩「浏览器里跑 dev」这一条没有 Rust 的退路。
 */
let systemDark: boolean = (() => {
  const boot = window.__TODO_BOOT__?.systemDark;
  return typeof boot === "boolean" ? boot : prefersDark();
})();

export function resolveMode(mode: ModePref): ResolvedMode {
  if (mode === "auto") return systemDark ? "dark" : "light";
  return mode;
}

/**
 * 系统明暗变了。
 *
 * 只有「跟随系统」才跟着动：用户显式选了浅色/深色就该尊重他，系统怎么切都别去
 * 覆盖。真变了才重画，否则每次切窗口焦点都会白跑一遍材质同步。
 */
export function setSystemDark(dark: boolean): void {
  if (systemDark === dark) return;
  systemDark = dark;
  if (appearance.mode === "auto") applyAppearance(appearance);
}

/**
 * 明暗模式变化的订阅者。
 *
 * 材质模块靠它让 Mica 跟着变深浅：窗口的 immersive dark mode 不会自己
 * 跟着应用内的主题走，不同步就会一直停在启动时那一套。
 */
type ModeListener = (mode: ResolvedMode) => void;
const modeListeners = new Set<ModeListener>();

export function onModeChange(listener: ModeListener): void {
  modeListeners.add(listener);
}

/** 把偏好写到 <html> 上，CSS 只认这两个 data 属性 */
export function applyAppearance(value: Appearance): ResolvedMode {
  const root = document.documentElement;
  const resolved = resolveMode(value.mode);

  root.dataset.theme = value.theme;
  root.dataset.mode = resolved;
  // color-scheme 决定原生控件的配色：日期选择器、滚动条、输入框光标
  root.style.colorScheme = resolved;

  for (const listener of modeListeners) listener(resolved);

  return resolved;
}

/** 全局单例。组件直接读它，不必各自维护一份状态 */
export const appearance = reactive<Appearance>(readAppearance());

function commit(): void {
  applyAppearance(appearance);
  saveAppearance(appearance);
}

export function setTheme(id: ThemeId): void {
  if (appearance.theme === id) return;
  appearance.theme = id;
  commit();
}

export function setMode(mode: ModePref): void {
  if (appearance.mode === mode) return;
  appearance.mode = mode;
  commit();
}

/**
 * 只改偏好，不负责真正开关材质。
 *
 * 材质是窗口级的效果，得由 Rust 调 DWM；这里写偏好，material.ts 负责
 * 同步给 Rust 并按实际结果修正界面。
 */
export function setMaterial(enabled: boolean): void {
  if (appearance.material === enabled) return;
  appearance.material = enabled;
  commit();
}

/**
 * 只改偏好，不负责真正让窗口透明。
 *
 * 和材质一样是窗口级效果，得由 Rust 清 WebView2 的底色；
 * 这里写偏好，material.ts 负责同步并按实际结果修正界面。
 */
export function setTranslucent(enabled: boolean): void {
  if (appearance.translucent === enabled) return;
  appearance.translucent = enabled;
  commit();
}

/**
 * 老版本把偏好存在 localStorage，升级到 `settings.json` 之后搬一次。
 *
 * 只在 Rust 报告「这个文件是本次启动才生成的」时动手，否则会把用户后来
 * 在文件里手改的值又盖回旧值。搬完就把旧键删掉，下次不会再命中。
 */
export function migrateLegacyAppearance(): void {
  if (!window.__TODO_BOOT__?.freshAppearance) return;

  const legacy = fromStorage();
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // 删不掉也无妨：settings.json 已经不是新建的了，下次不会走这条路
  }

  if (!legacy) return;

  appearance.theme = legacy.theme;
  appearance.mode = legacy.mode;
  appearance.material = legacy.material;
  appearance.translucent = legacy.translucent;
  applyAppearance(appearance);
  saveAppearance(appearance);
}

/**
 * 订阅系统明暗。
 *
 * Tauri 下走 Rust 推来的事件：那边收到 `WM_SETTINGCHANGE` 后重读注册表再发过来，
 * 比媒体查询可靠——媒体查询的值可能被 wry 钉死，而且它只反映 WebView 自己的看法。
 *
 * 浏览器里跑 dev 没有这条链路，退回媒体查询。`addEventListener` 在老 Safari 上
 * 没有，所以用可选调用挡住，宁可不跟随也别抛错。
 */
function watchSystemDark(): void {
  if (isTauriRuntime) {
    void listen<{ dark: boolean }>(SYSTEM_THEME_EVENT, (event) => {
      setSystemDark(event.payload.dark);
    }).catch((err: unknown) => {
      console.warn("订阅系统明暗失败", err);
    });
    return;
  }

  const query = window.matchMedia("(prefers-color-scheme: dark)");
  query.addEventListener?.("change", (event) => setSystemDark(event.matches));
}

/**
 * 启动时调用一次。
 *
 * 首屏的颜色其实已经由 index.html 的内联脚本设好了，这里只负责两件后续的事：
 * 一是重放一次，把 `data-mode` 之类可能被 HMR 打散的状态校准回来；
 * 二是在「跟随系统」下订阅系统切换。
 */
export function initAppearance(): void {
  applyAppearance(appearance);
  watchSystemDark();
}

/** 浮层色点用的两个色值：浅色模式下取深一档，深色模式下取亮一档 */
export function swatchStyle(theme: ThemeDef): string {
  const light = `oklch(0.52 ${theme.chroma} ${theme.hue})`;
  const dark = `oklch(0.76 ${theme.chroma * 0.95} ${theme.hue})`;
  return `--swatch-light: ${light}; --swatch-dark: ${dark}`;
}
