//! Windows 11 原生窗口材质（Mica）。
//!
//! Mica 是 DWM 在窗口**背后**画的一层壁纸取样，窗口本身不参与绘制，
//! 所以有两个前提：
//!
//! 1. 窗口必须是透明的（`tauri.conf.json` 里的 `"transparent": true`）。
//!    它在 tao 里实现成 `DwmEnableBlurBehindWindow` + 空 region，等价于
//!    把「玻璃区域」扩到整个客户区。没有这一步，客户区不是玻璃，
//!    DWM 只会在非客户区画材质，自绘标题栏的应用就会得到一片纯黑。
//!    注意它不是 `WS_EX_LAYERED`，所以 Win11 的原生圆角与投影都还在。
//! 2. webview 的背景要跟着透明。窗口透明只解决了外层，WebView2 自己
//!    还会铺一层不透明的白，要把它的 `DefaultBackgroundColor` 也置空。
//!
//! 还有一个「时机」要求，和前两条一样会影响观感：**必须在窗口显示之前设好**。
//! 窗口一露脸就带着材质，用户看到的是「直接出现」；等前端加载完再调命令，
//! 中间那段时间窗口是透明的（没有背衬），看起来就是先透明、再慢慢变材质。
//! 所以 `lib.rs` 里窗口用 `visible(false)` 建，`apply` 之后才 `show`。

/// Mica 需要的最低系统版本。
///
/// 公开的 `DWMWA_SYSTEMBACKDROP_TYPE` 要 Win11 22H2（build 22621），
/// 但 21H2（build 22000）能用未公开的 `DWMWA_MICA_EFFECT` 打开，
/// window-vibrancy 两条路都走，所以门槛取 22000。
#[cfg(windows)]
const MIN_BUILD: u32 = 22000;

/// 当前系统是否支持 Mica。
pub fn supported() -> bool {
    #[cfg(windows)]
    {
        windows_version::OsVersion::current().build >= MIN_BUILD
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// 应用内的明暗偏好解析成「要不要深色 Mica」。
///
/// `auto` 不能猜：窗口创建时 tao 已经按注册表的 `AppsUseLightTheme` 算过一次
/// 主题（见 tao 的 `try_window_theme`），`window.theme()` 拿的就是这个值，
/// 和 WebView2 里 `prefers-color-scheme` 同源，因此和前端算出来的一致。
///
/// 为什么不由前端算好再传过来：每次都要多一次 IPC 往返，而这一步现在发生在
/// 窗口显示**之前**，早一步设好就能少一帧「透明但没材质」。
pub fn dark_from_mode(window: &tauri::WebviewWindow, mode: &str) -> bool {
    match mode {
        "dark" => true,
        "light" => false,
        _ => matches!(window.theme(), Ok(tauri::Theme::Dark)),
    }
}

/// 打开或关闭 Mica，返回操作之后材质是否生效。
///
/// 调用方（前端）拿这个返回值决定要不要把界面切成透明版式：
/// 只有真生效了才透明，否则会露出没有背衬的窗口底色。
///
/// `dark` 必须跟着应用内的明暗走，不能省。Mica 的深浅由窗口的
/// `DWMWA_USE_IMMERSIVE_DARK_MODE` 决定，而窗口默认跟随的是**系统**主题。
/// 系统浅色、应用内选了深色时，不传这个参数就会得到一块浅色 Mica，
/// 半透明的界面区域全部发白。
///
/// `translucent` 是另一件事：没有材质时是否仍让桌面透上来。它只是把
/// WebView2 的底色清空，不碰 DWM，所以 Win10 上同样可用。
///
/// 两件事必须从一个入口一起算：它们都在动 WebView2 的底色，拆成两个
/// 命令就会互相覆盖——关材质的那条路会把底色恢复成不透明，顺手把
/// 用户要的纯透明也打死。
pub fn apply(
    window: &tauri::WebviewWindow,
    material: bool,
    translucent: bool,
    dark: bool,
) -> bool {
    #[cfg(windows)]
    {
        let material_active =
            material && supported() && window_vibrancy::apply_mica(window, Some(dark)).is_ok();

        if !material_active {
            // 没开成、或用户关掉了，都要把 DWM 的背衬复位：
            // 否则窗口背后还留着上一次设过的材质。
            let _ = window_vibrancy::clear_mica(window);
        }

        // 底色由「材质」和「纯透明」共同决定，规则是两者任一成立就清空。
        // 都关时必须恢复不透明，否则窗口底下什么都没有，界面会变成一片透明。
        let transparent = material_active || translucent;
        let _ = window.set_background_color(if transparent {
            Some(tauri::window::Color(0, 0, 0, 0))
        } else {
            None
        });

        material_active
    }
    #[cfg(not(windows))]
    {
        let _ = (window, material, translucent, dark);
        false
    }
}
