mod commands;
mod context_menu;
mod material;
mod model;
mod release_notes;
mod reminder;
mod settings;
mod storage;
mod sys_theme;
mod update;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use model::Store;
use reminder::ReminderLog;
use settings::SettingsStore;
use storage::Storage;

/// 探测目录是否真的可写。
///
/// 不能只靠 `create_dir_all`：装在 `Program Files` 时，如果子目录已被安装器或
/// 管理员提前建好，`create_dir_all` 对已存在的只读目录也会返回 `Ok(())`，
/// 等到真正保存数据时才会持续报 `PermissionDenied`。这里实际建一个空探测文件
/// 并立刻删掉，确认当前用户确实能在里面落盘。
fn is_writable_dir(dir: &Path) -> bool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SEQ: AtomicUsize = AtomicUsize::new(0);

    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }

    let probe = dir.join(format!(
        ".todo-write-probe-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 优先用可执行文件同级的目录，这样整个安装目录可以拷走即用。
///
/// 装在 Program Files 这类只读位置时探测失败返回 `None`，
/// 由调用方退回当前用户可写的位置。写不出文件比没有数据更难查问题，
/// 所以宁可换个位置。
fn sibling_dir(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join(name);
    is_writable_dir(&dir).then_some(dir)
}

/// 日志目录：安装目录同级的 `logs/`。
fn log_dir() -> PathBuf {
    sibling_dir("logs").unwrap_or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("com.todo.desktop")
            .join("logs")
    })
}

/// 任务数据目录：安装目录同级的 `data/`。
fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match sibling_dir("data") {
        Some(dir) => Ok(dir),
        None => app.path().app_data_dir(),
    }
}

/// 按「安装目录可写优先、否则退回用户目录」选定 `settings.json` 的落点。
fn resolve_settings_path<E>(
    exe_dir: Option<&Path>,
    fallback_dir: impl FnOnce() -> Result<PathBuf, E>,
) -> Result<PathBuf, E> {
    if let Some(dir) = exe_dir.filter(|dir| is_writable_dir(dir)) {
        return Ok(dir.join("settings.json"));
    }
    Ok(fallback_dir()?.join("settings.json"))
}

/// 设置文件：安装目录**根**下的 `settings.json`，和 exe、`data/`、`logs/` 并排。
///
/// 单独放在根目录而不是 `data/`：它跟 `tasks.json` 不同，是给人直接打开改的
/// 配置文件，摆在外面一眼能找到。写不进去（装在 Program Files）时退回
/// 用户可写目录。
fn settings_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let exe = std::env::current_exe().ok();
    let exe_dir = exe.as_deref().and_then(Path::parent);
    resolve_settings_path(exe_dir, || app.path().app_data_dir())
}

/// 应用状态。命令（`commands.rs`）只读它，写入由启动流程与托盘退出共享。
///
/// 字段不设 `pub`：命令是本模块的子模块，天然能访问父模块的私有字段，
/// 而库外没有别的地方该碰它。
struct AppState {
    store: Mutex<Store>,
    storage: Storage,
    notice: Mutex<Option<String>>,
    reminders: Mutex<ReminderLog>,
    settings: SettingsStore,
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn save_now(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>()
        && let Ok(store) = state.store.lock()
        && let Err(err) = state.storage.save(&store)
    {
        log::error!("保存失败：{err:#}");
    }
}

fn quit_app(app: &AppHandle) {
    save_now(app);
    app.exit(0);
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("Todo")
        .menu(&menu)
        // 左键单击直接开窗口，右键才出菜单
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// 把「开机自启」这项偏好同步到系统的启动项。
///
/// 文件是意图，注册表是事实，两边必须对齐：用户在设置里关掉之后，如果只在
/// 文件里记一笔而注册表还留着，下次开机照样会自己起来。
///
/// 打不开注册表时要把错误交回去，让设置页把开关退回去——显示「开」而实际
/// 没开，比不给这个开关更让人恼火。
///
/// debug 构建一律不碰：`target/debug/todo.exe` 注册进去只会变成一个开机
/// 就报错的启动项。此时 `autostart_available` 返回 false，界面上的开关是禁用的。
#[cfg(not(debug_assertions))]
fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;

    let autolaunch = app.autolaunch();
    let current = autolaunch
        .is_enabled()
        .map_err(|err| format!("查询开机自启状态失败：{err}"))?;

    // 已经一致就不要重复写注册表：每次启动都写一遍既慢又容易撞上杀软
    if current == enabled {
        return Ok(());
    }

    let result = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    result.map_err(|err| {
        format!(
            "{}开机自启失败：{err}",
            if enabled { "注册" } else { "取消" }
        )
    })
}

#[cfg(debug_assertions)]
fn apply_autostart(_app: &AppHandle, _enabled: bool) -> Result<(), String> {
    Ok(())
}

/// 开发模式下开机自启这个开关不可用，前端据此把它禁用。
fn autostart_available() -> bool {
    !cfg!(debug_assertions)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut log_targets = vec![tauri_plugin_log::Target::new(
        tauri_plugin_log::TargetKind::Folder {
            path: log_dir(),
            file_name: Some("todo".into()),
        },
    )];

    // 开发时同时往终端打一份，省得每次都去翻文件
    if cfg!(debug_assertions) {
        log_targets.push(tauri_plugin_log::Target::new(
            tauri_plugin_log::TargetKind::Stdout,
        ));
    }

    tauri::Builder::default()
        // single-instance 必须第一个注册，否则第二个实例会先把窗口画出来
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app);
        }))
        // 单文件 1MB，保留最近 5 个，超出按日期滚动
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets(log_targets)
                .max_file_size(1024 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
                // 默认是 UTC，翻日志时还得自己加八小时，改成跟随本地时区
                .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
                .level(if cfg!(debug_assertions) {
                    log::LevelFilter::Debug
                } else {
                    log::LevelFilter::Info
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        // 更新：endpoint 与公钥写在 tauri.conf.json 的 plugins.updater 里。
        // 这里只把插件挂上；检查与下载由设置页的弹窗触发 update.rs 里的命令，
        // 因为只有 Rust 端拿着 Update 句柄才能推进度、也才能中断下载。
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .setup(|app| {
            // 让崩溃也落进日志文件。release 是 windows 子系统，没有控制台，
            // panic 信息不这么接一手就彻底丢了。
            let default_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                log::error!("panic: {info}");
                default_hook(info);
            }));

            let dir = data_dir(app.handle())?;
            let legacy_dir = app.path().app_data_dir()?;

            // 老版本把任务存在 %APPDATA%，换到 data/ 后第一次启动搬一次。
            // 只复制不移动：旧位置留着当备份，搬坏了还能捞回来。
            if !dir.join("tasks.json").exists() {
                for name in ["tasks.json", "reminders.json"] {
                    let from = legacy_dir.join(name);
                    if from.is_file()
                        && let Err(err) = std::fs::copy(&from, dir.join(name))
                    {
                        log::warn!("从 {from:?} 迁移 {name} 失败：{err}");
                    }
                }
                if legacy_dir.join("tasks.json").is_file() {
                    log::info!("任务数据已从 {legacy_dir:?} 迁到 {dir:?}");
                }
            }

            let settings_store = SettingsStore::new(settings_path(app.handle())?);
            // 要在 load 之前问：load 读不到会立刻补一份默认文件，问晚了永远是 false
            let fresh_appearance = !settings_store.exists();
            let settings = settings_store.load();
            let appearance = &settings.appearance;

            let storage = Storage::new(dir.join("tasks.json"));
            let (store, notice) = storage.load();
            let reminders = ReminderLog::load(dir.join("reminders.json"));

            if let Some(msg) = &notice {
                log::warn!("{msg}");
            }

            // 系统明暗一次读好：首屏注入和启动日志共用，别读两遍
            let system_dark = sys_theme::is_dark(false);

            log::info!(
                "启动 v{}，任务 {} 条，列表 {} 条，外观 {}/{}，系统{}",
                env!("CARGO_PKG_VERSION"),
                store.tasks.len(),
                store.lists.len(),
                appearance.theme,
                appearance.mode,
                if system_dark { "深色" } else { "浅色" }
            );

            app.manage(AppState {
                store: Mutex::new(store),
                storage,
                settings: settings_store,
                notice: Mutex::new(notice),
                reminders: Mutex::new(reminders),
            });

            // 更新插件的状态单独管：它只服务设置页的弹窗，和任务数据无关
            app.manage(update::UpdateState::new());

            // 窗口在这里建而不是写在 tauri.conf.json 里，唯一的理由是
            // initialization_script：它在 HTML 解析之前执行，前端第一帧就能
            // 拿到外观偏好，不必等异步 invoke，也就没有配色跳变。
            //
            // 材质先按「偏好 + 系统支不支持」预测一个结果给首屏用。真实结果
            // 由下面 build 之后的 apply 决定，正常情况下两者一致；不一致时
            // 前端 initMaterial 会在几十毫秒内把它纠正过来。
            let predicted_material = appearance.material && material::supported();

            let boot = serde_json::json!({
                "appearance": appearance,
                // settings.json 这次才第一次生成，前端据此决定要不要把
                // 老版本留在 localStorage 里的偏好迁移过来
                "freshAppearance": fresh_appearance,
                // 系统此刻的明暗。前端「跟随系统」只认它，不再问 WebView 的
                // prefers-color-scheme —— 那个值可能被钉死（见 sys_theme.rs）。
                // 这里还没有窗口，所以退路按浅色算：真读不到注册表时宁可先画
                // 一帧浅色，也好过按深色画完再跳回来。
                "systemDark": system_dark,
                // 首屏的 data-material 直接用它，不必先按偏好画成透明再看结果
                "materialActive": predicted_material,
                // 材质自己带背衬，两者同时成立时以材质为准，所以这里排掉材质。
                // 前端据此设 data-translucent，避免首帧先画成半透明再跳回来。
                "translucentActive": !predicted_material && appearance.translucent,
                // 行为偏好也一并注入：设置页打开就能显示当前值，不必异步 invoke
                "behavior": &settings.behavior,
                "autostartAvailable": autostart_available(),
            });
            let script = format!("window.__TODO_BOOT__ = {};", serde_json::to_string(&boot)?);

            let window = tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
                .title("Todo")
                .inner_size(1100.0, 680.0)
                .min_inner_size(760.0, 520.0)
                .center()
                .resizable(true)
                // 透明是 Mica 的前提，见 material.rs 顶部说明
                .transparent(true)
                .decorations(false)
                // 先藏着：窗口一旦露脸，用户就会看到「透明但还没材质」那一帧
                .visible(false)
                .initialization_script(script)
                .build()?;

            // 右键菜单是 WebView2 自带的「刷新 / 另存为 / 打印 / 检查」，
            // 和界面不搭，建完窗口立刻关掉（见 context_menu.rs）
            context_menu::disable(&window);

            // 窗口已存在但还没显示，这时候把背衬设好。这一步不等前端、
            // 不等页面加载，所以用户第一次看见窗口时底色就已经是对的。
            let dark = material::dark_from_mode(&window, &appearance.mode);
            let material_active = material::apply(
                &window,
                appearance.material,
                appearance.translucent,
                dark,
            );
            log::info!(
                "窗口背衬：材质{}（{}），纯透明{}",
                if material_active { "已启用" } else { "未启用" },
                if dark { "深色" } else { "浅色" },
                if appearance.translucent {
                    "已开启"
                } else {
                    "未开启"
                }
            );
            if material_active != predicted_material {
                log::warn!("材质状态与预测不一致：预测 {predicted_material}，实际 {material_active}");
            }

            // 两种「不露脸」的情况：开机自启带着 --hidden，或者用户勾了
            // 「启动时最小化」。窗口本来就是隐藏着建出来的，这里只要不 show。
            //
            // --hidden 与偏好分开判断，不合并成一个开关：自启时弹窗基本没人要，
            // 而手动双击图标却什么都不出现会让人以为程序坏了。
            let hidden_by_arg = std::env::args().any(|arg| arg == "--hidden");
            if !hidden_by_arg && !settings.behavior.start_minimized {
                let _ = window.show();
                let _ = window.set_focus();
            }

            build_tray(app.handle())?;

            // 启动时对一次注册表：用户上次关掉自启后又手工把它加回来，
            // 这一次会按文件里的意图改回去，开关显示什么就是什么。
            if let Err(err) = apply_autostart(app.handle(), settings.behavior.autostart) {
                log::warn!("{err}");
            }

            reminder::spawn(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_tasks,
            commands::save_state,
            commands::save_appearance,
            commands::save_behavior,
            commands::window_material_supported,
            commands::set_window_backdrop,
            update::check_update,
            update::download_update,
            update::cancel_update_download,
            update::install_update
        ])
        .on_window_event(|window, event| {
            // 系统明暗变了。前端「跟随系统」全靠这条：不再去问 WebView 的
            // prefers-color-scheme（那个值可能被 wry 钉死），改由这里重新读
            // 注册表再推过去。`fallback` 用窗口现有主题，注册表读不到时不至于猜反。
            if let tauri::WindowEvent::ThemeChanged(_) = event {
                let fallback = matches!(window.theme(), Ok(tauri::Theme::Dark));
                let _ = window.emit(
                    sys_theme::EVENT,
                    sys_theme::State {
                        dark: sys_theme::is_dark(fallback),
                    },
                );
            }

            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // 关闭窗口关不掉进程：定时提醒靠进程活着，随手关窗就退出的话，
                // 用户设的提醒会跟着一起消失。真正的退出走托盘菜单里的「退出」。
                //
                // 但这条得让用户能改——有人就是不想留一个后台进程，所以读一次
                // 偏好，选了「退出程序」就照做。
                let to_tray = window
                    .app_handle()
                    .try_state::<AppState>()
                    .map(|state| state.settings.current().behavior.close_to_tray)
                    // 读不到偏好（理论上不会）时退回旧行为，宁可留在托盘里
                    .unwrap_or(true);

                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                    save_now(window.app_handle());
                } else {
                    // 真退出：先把最后一次改动落盘，再结束进程
                    quit_app(window.app_handle());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("启动 Tauri 应用失败");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_dir_probe_creates_dir_and_leaves_no_probe_file() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("data");

        assert!(is_writable_dir(&sub));
        assert!(sub.is_dir());

        let entries: Vec<_> = std::fs::read_dir(&sub).unwrap().collect();
        assert!(entries.is_empty(), "探测后不能残留临时文件：{entries:?}");
    }

    #[test]
    fn settings_path_prefers_writable_exe_dir_and_falls_back_when_blocked() {
        let exe_dir = tempfile::tempdir().unwrap();
        let fallback_dir = tempfile::tempdir().unwrap();

        let chosen =
            resolve_settings_path::<()>(Some(exe_dir.path()), || Ok(fallback_dir.path().into()))
                .unwrap();
        assert_eq!(chosen, exe_dir.path().join("settings.json"));

        // 用普通文件挡在路径上模拟不可写的目标位置
        let blocked = exe_dir.path().join("not-a-dir");
        std::fs::write(&blocked, "file").unwrap();

        let fallen_back =
            resolve_settings_path::<()>(Some(&blocked), || Ok(fallback_dir.path().into())).unwrap();
        assert_eq!(fallen_back, fallback_dir.path().join("settings.json"));
    }
}
