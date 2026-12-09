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
use crate::settings::Appearance;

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

/// 保存外观偏好。前端每次改主题、明暗或材质开关后调用一次。
///
/// 写盘失败不回滚界面：外观是即时生效的，回滚反而会让用户觉得
/// 「点了没反应」。失败只记日志，下一次改动会再试一遍。
#[tauri::command]
pub fn save_appearance(appearance: Appearance, state: State<'_, AppState>) -> Result<(), String> {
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
pub fn window_material_supported() -> bool {
    material::supported()
}

/// 开关 Mica，返回操作后材质是否真的生效。
///
/// 返回 false 时前端必须退回不透明版式：Mica 没开成而界面已经透明，
/// 用户看到的就是一块没有背衬的窗口。
///
/// `dark` 是应用内当前解析出的明暗，用来让 Mica 取深色或浅色那一套。
#[tauri::command]
pub fn set_window_material(window: tauri::WebviewWindow, enabled: bool, dark: bool) -> bool {
    material::apply(&window, enabled, dark)
}
