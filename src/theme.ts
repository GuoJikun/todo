import { reactive } from "vue";

/**
 * 外观偏好：一套主题色 + 一种明暗模式。
 *
 * 为什么存在 localStorage 而不是 tasks.json：
 *
 * 1. 首屏必须同步生效。读 tasks.json 要走异步 invoke，等它回来界面已经
 *    按默认色画完了，切主题会明显闪一下。localStorage 能在 index.html 里
 *    同步读完再绘制。
 * 2. 主题是设备级偏好，不是用户数据。它不该被撤销栈记录，也不该混进
 *    需要手工编辑的任务文件里。
 *
 * 代价是重装或清缓存会回默认值，这个取舍是刻意的。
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

/** 与 index.html 里的内联脚本共用，改一处必须同步另一处 */
const STORAGE_KEY = "todo.appearance";

export interface Appearance {
  theme: ThemeId;
  mode: ModePref;
}

const isThemeId = (value: unknown): value is ThemeId =>
  THEMES.some((theme) => theme.id === value);

const isMode = (value: unknown): value is ModePref =>
  value === "light" || value === "dark" || value === "auto";

/** 读偏好。任何异常都退回默认值，不能让主题把界面拖死 */
export function readAppearance(): Appearance {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { theme: DEFAULT_THEME, mode: DEFAULT_MODE };

    const parsed = JSON.parse(raw) as Partial<Appearance> | null;
    return {
      theme: isThemeId(parsed?.theme) ? parsed.theme : DEFAULT_THEME,
      mode: isMode(parsed?.mode) ? parsed.mode : DEFAULT_MODE,
    };
  } catch {
    return { theme: DEFAULT_THEME, mode: DEFAULT_MODE };
  }
}

function saveAppearance(value: Appearance): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
  } catch {
    // 无痕模式或磁盘配额满时写不进去。当次仍然生效，只是重启后回到默认
  }
}

const prefersDark = () =>
  typeof window !== "undefined" &&
  window.matchMedia("(prefers-color-scheme: dark)").matches;

export function resolveMode(mode: ModePref): ResolvedMode {
  if (mode === "auto") return prefersDark() ? "dark" : "light";
  return mode;
}

/** 把偏好写到 <html> 上，CSS 只认这两个 data 属性 */
export function applyAppearance(value: Appearance): ResolvedMode {
  const root = document.documentElement;
  const resolved = resolveMode(value.mode);

  root.dataset.theme = value.theme;
  root.dataset.mode = resolved;
  // color-scheme 决定原生控件的配色：日期选择器、滚动条、输入框光标
  root.style.colorScheme = resolved;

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
 * 启动时调用一次。
 *
 * 首屏的颜色其实已经由 index.html 的内联脚本设好了，这里只负责两件后续的事：
 * 一是把可能被清掉的偏好重新写回，二是在「跟随系统」下监听系统切换。
 */
export function initAppearance(): void {
  applyAppearance(appearance);

  const query = window.matchMedia("(prefers-color-scheme: dark)");
  const onSystemChange = () => {
    // 只有「跟随系统」才需要响应，用户显式选了浅色就别去覆盖他
    if (appearance.mode !== "auto") return;
    applyAppearance(appearance);
  };

  if (typeof query.addEventListener === "function") {
    query.addEventListener("change", onSystemChange);
  }
}

/** 浮层色点用的两个色值：浅色模式下取深一档，深色模式下取亮一档 */
export function swatchStyle(theme: ThemeDef): string {
  const light = `oklch(0.52 ${theme.chroma} ${theme.hue})`;
  const dark = `oklch(0.76 ${theme.chroma * 0.95} ${theme.hue})`;
  return `--swatch-light: ${light}; --swatch-dark: ${dark}`;
}
