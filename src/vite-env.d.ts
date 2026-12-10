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
    translucent?: boolean;
  };
  /** `settings.json` 是这次启动才生成的（老用户升级上来第一次跑） */
  freshAppearance?: boolean;
  /**
   * 材质在窗口显示之前是否真的生效了。
   *
   * 由 Rust 在 `build` 之后立即算出，不是按偏好推测的，所以首屏的
   * `data-material` 可以直接用，不会出现「先透明、再跳回不透明」。
   */
  materialActive?: boolean;
  /**
   * 没有材质时，窗口是否已经在透。
   *
   * 与 `materialActive` 互斥：材质生效时恒为 false。同样是 Rust 在
   * 显示窗口之前算出来的实际结果，不是按偏好推测的。
   */
  translucentActive?: boolean;
  /** 行为偏好，字段与 Rust 侧 `settings::Behavior` 一致 */
  behavior?: {
    autostart?: boolean;
    closeToTray?: boolean;
    startMinimized?: boolean;
  };
  /**
   * 开机自启这个开关能不能用。
   *
   * 开发模式恒为 false：debug 的 exe 在 `target/debug` 下，注册进去只会变成
   * 一个开机就报错的启动项，所以 Rust 那边干脆不碰。
   */
  autostartAvailable?: boolean;
}

interface Window {
  __TODO_BOOT__?: TodoBootSnapshot;
}

declare module "*.vue" {
  import type { DefineComponent } from "vue";
  const component: DefineComponent<{}, {}, any>;
  export default component;
}
