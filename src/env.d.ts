/// <reference types="vite/client" />

/**
 * 这个文件必须是 ambient（顶层不出现 import / export），否则
 * `declare module "*.vue"` 会失效——通配符模块声明只认全局脚本文件。
 * 所以下面用 import type 表达式取类型，而不是把类型 import 到顶部。
 */

/** 由 vite.config.ts 的 define 注入，值来自 package.json 的 version */
declare const __APP_VERSION__: string;

/**
 * Rust 注入的启动快照。类型定义在 `types/boot.ts`，那边能被 import，
 * 这里的声明只负责把它挂到 window 上。
 */
interface Window {
  __TODO_BOOT__?: import("./types/boot").TodoBootSnapshot;
}

declare module "*.vue" {
  import type { DefineComponent } from "vue";
  const component: DefineComponent<{}, {}, any>;
  export default component;
}
