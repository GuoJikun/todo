//! 关掉 WebView2 自带的右键菜单。
//!
//! 那套菜单（「刷新 / 另存为 / 打印 / 检查」）是浏览器给的，和这个应用的界面
//! 完全不搭。页面里挡 `contextmenu` 只能挡住一部分，真正管住它的是
//! `ICoreWebView2Settings::AreDefaultContextMenusEnabled`。
//!
//! wry 把这个设置留成 WebView2 的默认值 `true`，Tauri 的配置里没有对应开关，
//! 只能建完窗口自己从 controller 上改。调用点在窗口 `show` 之前，这一步
//! 同步执行（`setup` 跑在主线程上，消息不会绕回队列），所以用户第一次右键
//! 时菜单已经是关的。
//!
//! 代价是输入框里也没有「粘贴」菜单了，但 Ctrl+C / Ctrl+V 照旧可用。

use tauri::WebviewWindow;

/// 禁用右键菜单。失败只记日志：菜单关不掉不影响别处。
pub fn disable(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        let result = window.with_webview(|webview| {
            // controller 一定拿得到，CoreWebView2 和 Settings 可能因为
            // webview 还没初始化好而失败，这里统一当成功路径处理并记一笔。
            let settings = unsafe { webview.controller().CoreWebView2() }
                .and_then(|core| unsafe { core.Settings() });

            match settings {
                Ok(settings) => {
                    if let Err(err) = unsafe { settings.SetAreDefaultContextMenusEnabled(false) } {
                        log::warn!("关闭 webview 右键菜单失败：{err}");
                    }
                }
                Err(err) => log::warn!("取 webview 设置失败，右键菜单仍然可用：{err}"),
            }
        });

        if let Err(err) = result {
            log::warn!("设置 webview 右键菜单失败：{err}");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}
