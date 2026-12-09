mod commands;
mod context_menu;
mod material;
mod model;
mod release_notes;
mod reminder;
mod settings;
mod storage;
mod update;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use model::Store;
use reminder::ReminderLog;
use settings::SettingsStore;
use storage::Storage;

/// 优先用可执行文件同级的目录，这样整个安装目录可以拷走即用。
///
/// 装在 Program Files 这类只读位置时 `create_dir_all` 会失败，返回 `None`，
/// 由调用方退回当前用户可写的位置。写不出文件比没有数据更难查问题，
/// 所以宁可换个位置。
fn sibling_dir(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join(name);
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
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

/// 设置文件：安装目录**根**下的 `settings.json`，和 exe、`data/`、`logs/` 并排。
///
/// 单独放在根目录而不是 `data/`：它跟 `tasks.json` 不同，是给人直接打开改的
/// 配置文件，摆在外面一眼能找到。写不进去（装在 Program Files）时退回
/// 用户可写目录。
fn settings_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return Ok(dir.join("settings.json"));
    }
    Ok(app.path().app_data_dir()?.join("settings.json"))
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

/// 首次启动时把应用注册为开机自启。
///
/// 只在 release 下做：debug 构建的路径指向 target/debug/todo.exe，
/// 注册进去会变成一个开机就报错的启动项。
#[cfg(not(debug_assertions))]
fn register_autostart(app: &AppHandle) {
    use tauri_plugin_autostart::ManagerExt;

    let autolaunch = app.autolaunch();
    match autolaunch.is_enabled() {
        Ok(true) => {}
        Ok(false) => {
            if let Err(err) = autolaunch.enable() {
                log::warn!("注册开机自启失败：{err}");
            }
        }
        Err(err) => log::warn!("查询开机自启状态失败：{err}"),
    }
}

#[cfg(debug_assertions)]
fn register_autostart(_app: &AppHandle) {
    // 开发模式不写注册表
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
            let appearance = settings_store.load();

            let storage = Storage::new(dir.join("tasks.json"));
            let (store, notice) = storage.load();
            let reminders = ReminderLog::load(dir.join("reminders.json"));

            if let Some(msg) = &notice {
                log::warn!("{msg}");
            }

            log::info!(
                "启动 v{}，任务 {} 条，列表 {} 条，外观 {}/{}",
                env!("CARGO_PKG_VERSION"),
                store.tasks.len(),
                store.lists.len(),
                appearance.theme,
                appearance.mode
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
                "appearance": &appearance,
                // settings.json 这次才第一次生成，前端据此决定要不要把
                // 老版本留在 localStorage 里的偏好迁移过来
                "freshAppearance": fresh_appearance,
                // 首屏的 data-material 直接用它，不必先按偏好画成透明再看结果
                "materialActive": predicted_material,
                // 材质自己带背衬，两者同时成立时以材质为准，所以这里排掉材质。
                // 前端据此设 data-translucent，避免首帧先画成半透明再跳回来。
                "translucentActive": !predicted_material && appearance.translucent,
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

            // 开机自启时带 --hidden，静默落到托盘，不占用户桌面。
            // 窗口本来就是隐藏着建出来的，这里只要「不 show」即可。
            if !std::env::args().any(|arg| arg == "--hidden") {
                let _ = window.show();
                let _ = window.set_focus();
            }

            build_tray(app.handle())?;
            register_autostart(app.handle());

            reminder::spawn(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_tasks,
            commands::save_state,
            commands::save_appearance,
            commands::window_material_supported,
            commands::set_window_backdrop,
            update::check_update,
            update::download_update,
            update::cancel_update_download,
            update::install_update
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // 点 X 不等于退出：关掉窗口但进程留在托盘里，否则定时提醒就断了。
                // 真正的退出走托盘菜单里的「退出」。
                api.prevent_close();
                let _ = window.hide();
                save_now(window.app_handle());
            }
        })
        .run(tauri::generate_context!())
        .expect("启动 Tauri 应用失败");
}
