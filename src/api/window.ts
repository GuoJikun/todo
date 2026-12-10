import { invoke } from "@tauri-apps/api/core";

import { isTauriRuntime } from "./ipc";

/**
 * 窗口背衬。两个命令都在动 WebView2 的底色，所以只从这一处出去。
 */

/**
 * 系统是否支持 Mica。前端据此决定要不要显示这个开关。
 *
 * 只用来判断**材质**：毛玻璃走的是 Acrylic，Win10 1809 起就能用，
 * 不必因为 Mica 用不了就把它一起关掉。
 */
export async function windowMaterialSupported(): Promise<boolean> {
  if (!isTauriRuntime) return false;
  return invoke<boolean>("window_material_supported");
}

/**
 * 设置窗口背衬，返回操作后 Mica 是否真的生效。
 *
 * 材质与毛玻璃一次提交：两者都在决定窗口背衬与 WebView2 的底色，分成两次
 * 调用会互相覆盖。`dark` 不能省——Mica 的深浅由窗口的 immersive dark mode 决定，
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
