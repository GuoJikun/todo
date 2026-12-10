/**
 * Rust 在创建窗口时通过 `initialization_script` 注入的启动快照。
 *
 * 它在 HTML 解析之前就挂到 window 上，所以 `index.html` 的内联脚本能同步读到，
 * 前端第一帧就是正确的配色，不用等异步 invoke。
 *
 * 抽成独立文件而不是写在 `env.d.ts` 的 ambient 里，是为了能被 import：
 * 归一逻辑（`preferences/theme.ts`、`preferences/behavior.ts`）要拿它当入参，
 * 测试里也得能构造一份。ambient 类型是拿不到的。
 */
export interface TodoBootSnapshot {
  appearance?: {
    theme?: string;
    mode?: string;
    material?: boolean;
    translucent?: boolean;
  };
  /** `settings.json` 是这次启动才生成的（老用户升级上来第一次跑） */
  freshAppearance?: boolean;
  /**
   * 系统此刻是不是深色。
   *
   * 由 Rust 直接读注册表的 `AppsUseLightTheme`，不是 WebView 的
   * `prefers-color-scheme`——后者可能被 wry 钉死成具体值，"跟随系统"就会失效。
   * 首帧的 `data-mode` 用它算，之后的系统切换由 `system-theme` 事件跟进。
   */
  systemDark?: boolean;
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
