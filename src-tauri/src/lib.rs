mod model;
mod reminder;
mod storage;

use std::sync::Mutex;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};

use model::{Store, Task, TaskList};
use reminder::ReminderLog;
use storage::Storage;

struct AppState {
    store: Mutex<Store>,
    storage: Storage,
    notice: Mutex<Option<String>>,
    reminders: Mutex<ReminderLog>,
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
        eprintln!("[todo] 保存失败：{err:#}");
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
                eprintln!("[todo] 注册开机自启失败：{err}");
            }
        }
        Err(err) => eprintln!("[todo] 查询开机自启状态失败：{err}"),
    }
}

#[cfg(debug_assertions)]
fn register_autostart(_app: &AppHandle) {
    // 开发模式不写注册表
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // single-instance 必须第一个注册，否则第二个实例会先把窗口画出来
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let storage = Storage::new(dir.join("tasks.json"));
            let (store, notice) = storage.load();
            let reminders = ReminderLog::load(dir.join("reminders.json"));

            if let Some(msg) = &notice {
                eprintln!("[todo] {msg}");
            }

            app.manage(AppState {
                store: Mutex::new(store),
                storage,
                notice: Mutex::new(notice),
                reminders: Mutex::new(reminders),
            });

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
        .invoke_handler(tauri::generate_handler![load_tasks, save_state])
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
