mod material;
mod model;
mod reminder;
mod settings;
mod storage;

use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};

use model::{Store, Task, TaskList};
use reminder::ReminderLog;
use settings::{Appearance, SettingsStore};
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

struct AppState {
    store: Mutex<Store>,
    storage: Storage,
    notice: Mutex<Option<String>>,
    reminders: Mutex<ReminderLog>,
    settings: SettingsStore,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoadResult {
    tasks: Vec<Task>,
    lists: Vec<TaskList>,
    notice: Option<String>,
}

/// 启动时读一次。前端拿到后即成为状态的唯一来源。
#[tauri::command]
fn load_tasks(state: State<'_, AppState>) -> LoadResult {
    let store = state.store.lock().expect("store 锁已毒化");
    let notice = state.notice.lock().expect("notice 锁已毒化").take();

    LoadResult {
        tasks: store.tasks.clone(),
        lists: store.lists.clone(),
        notice,
    }
}

/// 全量覆盖保存。前端每次变更后调用一次。
///
/// 用全量而非增量，是因为前端才是状态权威：任何增量协议都要处理
/// "前端改了但没存上"和"存了但前端回滚"两类不一致，全量没有这个问题。
///
/// 任务和列表必须一起提交：两者有引用关系，分开存会出现任务指向不存在列表的中间态。
#[tauri::command]
fn save_state(
    tasks: Vec<Task>,
    lists: Vec<TaskList>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut store = state.store.lock().expect("store 锁已毒化");
    store.tasks = tasks;
    store.lists = lists;
    store.normalize();

    state
        .storage
        .save(&store)
        .map_err(|err| format!("保存失败：{err:#}"))
}

/// 保存外观偏好。前端每次改主题、明暗或材质开关后调用一次。
///
/// 写盘失败不回滚界面：外观是即时生效的，回滚反而会让用户觉得
/// 「点了没反应」。失败只记日志，下一次改动会再试一遍。
#[tauri::command]
fn save_appearance(appearance: Appearance, state: State<'_, AppState>) -> Result<(), String> {
    log::info!(
        "保存外观：{}/{}，材质 {}",
        appearance.theme,
        appearance.mode,
        appearance.material
    );
    state
        .settings
        .save(&appearance)
        .map_err(|err| format!("保存外观设置失败：{err:#}"))
}

/// 系统是否支持 Mica。前端据此决定要不要显示这个开关。
#[tauri::command]
fn window_material_supported() -> bool {
    material::supported()
}

/// 开关 Mica，返回操作后材质是否真的生效。
///
/// 返回 false 时前端必须退回不透明版式：Mica 没开成而界面已经透明，
/// 用户看到的就是一块没有背衬的窗口。
///
/// `dark` 是应用内当前解析出的明暗，用来让 Mica 取深色或浅色那一套。
#[tauri::command]
fn set_window_material(window: tauri::WebviewWindow, enabled: bool, dark: bool) -> bool {
    material::apply(&window, enabled, dark)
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

            // 窗口在这里建而不是写在 tauri.conf.json 里，唯一的理由是
            // initialization_script：它在 HTML 解析之前执行，前端第一帧就能
            // 拿到外观偏好，不必等异步 invoke，也就没有配色跳变。
            let boot = serde_json::json!({
                "appearance": &appearance,
                // settings.json 这次才第一次生成，前端据此决定要不要把
                // 老版本留在 localStorage 里的偏好迁移过来
                "freshAppearance": fresh_appearance,
            });
            let script = format!("window.__TODO_BOOT__ = {};", serde_json::to_string(&boot)?);

            tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
                .title("Todo")
                .inner_size(1100.0, 680.0)
                .min_inner_size(760.0, 520.0)
                .center()
                .resizable(true)
                // 透明是 Mica 的前提，见 material.rs 顶部说明
                .transparent(true)
                .decorations(false)
                .initialization_script(script)
                .build()?;

            build_tray(app.handle())?;
            register_autostart(app.handle());

            // 开机自启时带 --hidden，静默落到托盘，不占用户桌面
            if std::env::args().any(|arg| arg == "--hidden")
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.hide();
            }

            reminder::spawn(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_tasks,
            save_state,
            save_appearance,
            window_material_supported,
            set_window_material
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
