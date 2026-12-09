/// <reference types="vite/client" />

/** 由 vite.config.ts 的 define 注入，值来自 package.json 的 version */
declare const __APP_VERSION__: string;

/**
 * Rust 在窗口创建时通过 initialization_script 注入的启动快照。
 *
 * 它在 HTML 解析之前就挂到 window 上，所以 index.html 的内联脚本能同步读到，
 * 前端第一帧就是正确的配色，不用等异步 invoke。
 *
 * 这个变量在 dev 的 HMR 全量刷新后仍是**启动那一刻**的快照，可能已经过期，
 * 所以 theme.ts 还保留了 invoke 兜底。
 */
interface TodoBootSnapshot {
  appearance?: {
    theme?: string;
    mode?: string;
    material?: boolean;
  };
  /** `settings.json` 是这次启动才生成的（老用户升级上来第一次跑） */
  freshAppearance?: boolean;
}

interface Window {
  __TODO_BOOT__?: TodoBootSnapshot;
}

declare module "*.vue" {
  import type { DefineComponent } from "vue";
  const component: DefineComponent<{}, {}, any>;
  export default component;
}
