//! 前端能调用的全部命令。
//!
//! 集中在一个文件而不是散在 `lib.rs` 里：这些函数就是前后端唯一的边界，
//! `src/api.ts` 里每个 `invoke` 都能在这里找到对应实现，改协议时两边对着看
//! 最省事。`lib.rs` 只留启动装配——插件、托盘、窗口、事件。
//!
//! 命令本身不写业务规则：校验、归一、落盘分别由 `model`、`storage`、
//! `settings` 负责，这里只做「拿状态 → 调一下 → 转成前端要的形状」。

use serde::Serialize;
use tauri::State;

use crate::AppState;
use crate::material;
use crate::model::{Task, TaskList};
use crate::settings::{Appearance, Behavior};

/// 启动时一次性返回的数据。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadResult {
    tasks: Vec<Task>,
    lists: Vec<TaskList>,
    notice: Option<String>,
}

/// 启动时读一次。前端拿到后即成为状态的唯一来源。
#[tauri::command]
pub fn load_tasks(state: State<'_, AppState>) -> LoadResult {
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
pub fn save_state(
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

/// 保存外观偏好。前端每次改主题、明暗、材质或透明开关后调用一次。
///
/// 写盘失败不回滚界面：外观是即时生效的，回滚反而会让用户觉得
/// 「点了没反应」。失败只记日志，下一次改动会再试一遍。
#[tauri::command]
pub fn save_appearance(appearance: Appearance, state: State<'_, AppState>) -> Result<(), String> {
    log::info!(
        "保存外观：{}/{}，材质 {}，透明 {}",
        appearance.theme,
        appearance.mode,
        appearance.material,
        appearance.translucent
    );

    state
        .settings
        .set_appearance(appearance)
        .map_err(|err| format!("保存外观设置失败：{err:#}"))
}

/// 保存行为偏好：开机自启、关窗进托盘、启动时最小化。
///
/// 三项一起传：它们同属 `settings.json` 的 `behavior` 段，分开传会让
/// 结构体里的其余字段被默认值覆盖一遍。
///
/// 顺序是先动注册表、后落文件：注册表写失败就直接返回错误，文件保持原样，
/// 设置页据此把开关退回去。反过来先落文件的话，会出现「界面显示已关闭自启、
/// 实际还在自启」，而这种偏差用户只能靠重启才发现。
#[tauri::command]
pub fn save_behavior(
    app: tauri::AppHandle,
    behavior: Behavior,
    state: State<'_, AppState>,
) -> Result<(), String> {
    // 只有自启这一项真的变了才动注册表：改「关窗动作」时没必要碰系统设置，
    // 更不该因为注册表读不出来就让这次改动整个失败
    let prev_autostart = state.settings.current().behavior.autostart;
    let autostart_changed = prev_autostart != behavior.autostart;
    if autostart_changed {
        crate::apply_autostart(&app, behavior.autostart)?;
    }

    log::info!(
        "保存行为：自启 {}，关窗{}，启动时最小化 {}",
        if behavior.autostart { "开" } else { "关" },
        if behavior.close_to_tray {
            "进托盘"
        } else {
            "退出程序"
        },
        if behavior.start_minimized { "开" } else { "关" }
    );

    if let Err(err) = state.settings.set_behavior(behavior) {
        // 文件没写进去，前端会把开关弹回旧值；注册表也得跟着退回去，
        // 否则界面和内存回到旧状态而注册表已经翻了面。
        if autostart_changed
            && let Err(rollback_err) = crate::apply_autostart(&app, prev_autostart)
        {
            log::warn!("回滚开机自启注册表失败：{rollback_err}");
        }
        return Err(format!("保存行为设置失败：{err:#}"));
    }

    Ok(())
}

/// 系统是否支持 Mica。前端据此决定要不要显示这个开关。
///
/// 只用来判断**材质**：毛玻璃走 Acrylic，Win10 1809 起就有，别连带一起关掉。
#[tauri::command]
pub fn window_material_supported() -> bool {
    material::supported()
}

/// 设置窗口背衬，返回操作后材质是否真的生效。
///
/// 材质和毛玻璃合成一个命令，因为它们都在决定窗口背衬与 WebView2 的底色，
/// 分开调会互相覆盖（详见 `material::apply`）。返回 false 时前端必须把材质
/// 开关退回关闭状态：Mica 没开成而偏好留着 true，下次启动会白发一次请求。
///
/// `dark` 是应用内当前解析出的明暗，用来让 Mica 取深色或浅色那一套。
#[tauri::command]
pub fn set_window_backdrop(
    window: tauri::WebviewWindow,
    material: bool,
    translucent: bool,
    dark: bool,
) -> bool {
    material::apply(&window, material, translucent, dark)
}
