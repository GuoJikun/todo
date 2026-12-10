//! Windows 的窗口背衬：Mica 与 Acrylic。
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
/// `auto` 不能猜：问 `sys_theme`，它读的是注册表里的 `AppsUseLightTheme`，
/// 和 tao 建窗口时算出来的、以及 WebView2 里 `prefers-color-scheme` 的**源头**
/// 是同一个键，所以三处不会打架。
///
/// 为什么不由前端算好再传过来：每次都要多一次 IPC 往返，而这一步现在发生在
/// 窗口显示**之前**，早一步设好就能少一帧「透明但没材质」。
pub fn dark_from_mode(window: &tauri::WebviewWindow, mode: &str) -> bool {
    match mode {
        "dark" => true,
        "light" => false,
        _ => crate::sys_theme::dark(window),
    }
}

/// 该装哪一种背衬。
///
/// 抽成纯函数是为了能测：优先级和「什么时候该清空底色」都在这里，
/// 写进 apply 里就只能靠肉眼核对三个 bool 的组合。
#[derive(Debug, PartialEq, Eq)]
struct Plan {
    material: bool,
    acrylic: bool,
}

/// 材质优先，其次毛玻璃，都没有就不动背衬。
///
/// `supported` 是系统给不给 Mica：给不了的时候不能让材质把毛玻璃一起挡掉，
/// 否则 Win10 上两项都落空。
fn plan(material: bool, supported: bool, translucent: bool) -> Plan {
    let material = material && supported;
    Plan {
        material,
        acrylic: !material && translucent,
    }
}

/// 打开或关闭窗口背衬，返回操作之后 Mica 是否生效。
///
/// 调用方（前端）拿这个返回值决定要不要把界面切成透明版式：
/// 只有真生效了才透明，否则会露出没有背衬的窗口底色。
///
/// `dark` 必须跟着应用内的明暗走，不能省。Mica 的深浅由窗口的
/// `DWMWA_USE_IMMERSIVE_DARK_MODE` 决定，而窗口默认跟随的是**系统**主题。
/// 系统浅色、应用内选了深色时，不传这个参数就会得到一块浅色 Mica，
/// 半透明的界面区域全部发白。
///
/// `translucent` 是另一件事：没有材质时是否仍让桌面透上来，并且**带模糊**。
/// 模糊只能由 DWM 合成层给——WebView2 自己也是透明的，页面里没有「背后」
/// 这一层，CSS 的 `backdrop-filter` 抓不到桌面，写多少都只会糊个寂寞。
/// 所以这里给的是系统 Acrylic：Win11 22H2 起走 `DWMSBT_TRANSIENTWINDOW`，
/// 更早的系统由 window-vibrancy 回落到 `ACCENT_ENABLE_ACRYLICBLURBEHIND`。
///
/// 三件事必须从一个入口一起算：它们都在动窗口背衬与 WebView2 的底色，
/// 拆成几个命令就会互相覆盖——关材质的那条路会把底色恢复成不透明，
/// 顺手把用户要的透明也打死。
pub fn apply(
    window: &tauri::WebviewWindow,
    material: bool,
    translucent: bool,
    dark: bool,
) -> bool {
    #[cfg(windows)]
    {
        // Mica / Acrylic / 无背衬共用 DWM 的同一个属性，后设的顶掉先设的。
        // 所以先一律复位再装当前要的那一种，不要「设完这个再清那个」——
        // clear_acrylic 在 Win11 上就是 DWMSBT_NONE，会把刚装好的 Mica 一起抹掉。
        let _ = window_vibrancy::clear_mica(window);
        let _ = window_vibrancy::clear_acrylic(window);

        // 谁优先、什么时候装，全部交给 plan()；调用失败则退化成「没装上」
        let want = plan(material, supported(), translucent);

        let material_active =
            want.material && window_vibrancy::apply_mica(window, Some(dark)).is_ok();

        let acrylic_active = if want.acrylic {
            // Acrylic 的色调跟 DWMWA_USE_IMMERSIVE_DARK_MODE 走，但 apply_acrylic
            // 不碰这个属性（它的 color 参数只对 Win10 那套旧接口有意义）。
            //
            // 这里**不能**用 window.set_theme()：它会走 tao 的 ThemeChanged，
            // wry 收到后调 WebView2 的 SetPreferredColorScheme，把
            // prefers-color-scheme 钉死成具体值。前端现在虽然改读注册表了
            // （见 sys_theme.rs），但钉死它还会顺带影响原生控件与
            // color-scheme 的默认值，没必要留这个副作用。
            // 借 apply_mica 设完这个 DWM 属性立刻复位，绕开那条链路。
            let _ = window_vibrancy::apply_mica(window, Some(dark));
            let _ = window_vibrancy::clear_mica(window);
            window_vibrancy::apply_acrylic(window, None).is_ok()
        } else {
            false
        };

        // 底色由「材质」「毛玻璃」和纯透明共同决定，规则是任一成立就清空。
        // 都关时必须恢复不透明，否则窗口底下什么都没有，界面会变成一片透明。
        let transparent = material_active || acrylic_active || translucent;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 材质优先于毛玻璃() {
        assert_eq!(
            plan(true, true, true),
            Plan {
                material: true,
                acrylic: false
            }
        );
    }

    #[test]
    fn 系统不支持材质时退到毛玻璃() {
        assert_eq!(
            plan(true, false, true),
            Plan {
                material: false,
                acrylic: true
            }
        );
    }

    #[test]
    fn 只开毛玻璃() {
        assert_eq!(
            plan(false, true, true),
            Plan {
                material: false,
                acrylic: true
            }
        );
    }

    #[test]
    fn 都不开时不动背衬() {
        assert_eq!(
            plan(false, true, false),
            Plan {
                material: false,
                acrylic: false
            }
        );
        assert_eq!(
            plan(true, false, false),
            Plan {
                material: false,
                acrylic: false
            }
        );
    }
}
