//! 系统明暗：自己读，不问 WebView。
//!
//! 为什么不沿用 WebView 的 `prefers-color-scheme`：那个值最终来自 WebView2 的
//! `PreferredColorScheme`，而 wry 会跟着 tao 的主题变化去设它。只要窗口被显式
//! 设过一次主题（`window.set_theme()`，哪怕只是为了给 Acrylic 调色），它就被钉
//! 成了一个具体值；此后系统怎么切，`matchMedia` 都不再反映，"跟随系统"看着就是
//! 点了没反应。
//!
//! 所以这里绕开那一层，直接读注册表：`AppsUseLightTheme` 是「应用」模式的明暗
//! （任务栏/开始菜单走的是另一个键 `SystemUsesLightTheme`，别混用），也正是 tao
//! 与 WebView2 各自去取的同一个源。读不到时退回调用方给的值——通常是窗口现有
//! 主题，至少不会把深浅猜反。
//!
//! 变化通知不用自己轮询：系统切明暗会广播 `WM_SETTINGCHANGE`，tao 收到后重新
//! 算一次主题并抛出 `WindowEvent::ThemeChanged`，`lib.rs` 在那里再读一次注册表
//! 并推给前端。比定时轮询省事，也不会慢半拍。

/// 推给前端的事件名。`src/preferences/theme.ts` 里监听的是同一个字符串。
pub const EVENT: &str = "system-theme";

/// 事件载荷。
///
/// 用对象而不是裸 `bool`：以后要多带一个字段（比如强调色）时，
/// 不必再改一次前后端的协议形状。
#[derive(Clone, Copy, serde::Serialize)]
pub struct State {
    pub dark: bool,
}

/// 系统此刻是不是深色。
///
/// `fallback` 是读不到注册表时的退路（非 Windows、精简系统、键被删掉）。
pub fn is_dark(fallback: bool) -> bool {
    #[cfg(windows)]
    let light = registry::apps_use_light();
    #[cfg(not(windows))]
    let light = None;

    is_dark_from(light, fallback)
}

/// 注册表取值 → 是不是深色。
///
/// 抽成纯函数是为了能测：`Some` / `None` 两条路各是什么行为，
/// 写进 `is_dark` 里就只能靠在一台真机上手切系统主题来验。
fn is_dark_from(light: Option<u32>, fallback: bool) -> bool {
    match light {
        // AppsUseLightTheme 是「1 = 浅色」，0 才是深色
        Some(light) => light == 0,
        None => fallback,
    }
}

/// 窗口主题作为退路时的快捷写法。
///
/// 只有「跟随系统」才该问这个：用户显式选了浅色/深色，加载器不该去猜。
pub fn dark(window: &tauri::WebviewWindow) -> bool {
    is_dark(matches!(window.theme(), Ok(tauri::Theme::Dark)))
}

#[cfg(windows)]
mod registry {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };

    /// 个性化设置。`AppsUseLightTheme` 与 `SystemUsesLightTheme` 同在这个键下。
    const SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    const VALUE: &str = "AppsUseLightTheme";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 读 `AppsUseLightTheme`。1 = 浅色，0 = 深色。
    pub fn apps_use_light() -> Option<u32> {
        let subkey = wide(SUBKEY);
        let mut key: HKEY = std::ptr::null_mut();

        let opened = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut key,
            )
        };
        if opened != ERROR_SUCCESS {
            return None;
        }

        let name = wide(VALUE);
        let mut kind = 0u32;
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;

        let queried = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                std::ptr::addr_of_mut!(data).cast::<u8>(),
                &mut size,
            )
        };
        unsafe { RegCloseKey(key) };

        // 类型和长度都要对：把这个值手改成字符串的情况真的会发生，
        // 直接按 u32 解释会读到一个垃圾数
        if queried == ERROR_SUCCESS && kind == REG_DWORD && size == 4 {
            Some(data)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 注册表为零时是深色() {
        assert!(is_dark_from(Some(0), false));
    }

    #[test]
    fn 注册表为一时是浅色() {
        assert!(!is_dark_from(Some(1), true));
    }

    #[test]
    fn 读不到时退回调用方给的值() {
        assert!(is_dark_from(None, true));
        assert!(!is_dark_from(None, false));
    }
}
