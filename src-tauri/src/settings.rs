//! 设备级偏好：安装目录根下的 `settings.json`。
//!
//! 为什么单开一个文件而不是塞进 `tasks.json`：
//!
//! 1. 它是设备级偏好，不是用户数据，不该进撤销栈，也不该混进那个
//!    用户可以手工编辑的任务文件里；
//! 2. 首屏必须在**建窗口之前**读到——Rust 读完注入给 webview，前端第一帧
//!    就是对的颜色。走异步 `invoke` 的话，界面会先按默认色画一帧再跳色。
//!
//! 放根目录而不是 `data/`：`tasks.json` 是应用自己维护的数据，用户不该动；
//! 这个文件是配置，摆在外面一眼能找到，改坏了也只是回默认值。
//!
//! 之前这套东西放在 localStorage，改成文件的根本原因是：任务数据已经搬到
//! 安装目录下了，外观却还留在 `%LOCALAPPDATA%` 的 WebView2 里，
//! 换台机器会回默认值，便携是断的。
//!
//! 文件里现在有两半：`appearance`（铺在根上）与 `behavior`（一个子对象）。
//! 形状差异是历史造成的——外观那四个键从第一版就在根上，为了不迁移老文件
//! 才用 `flatten` 原地保留；行为是后加的，收进子对象里也方便手工编辑。

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// 与 `src/theme.ts` 的 `THEMES` 一一对应，改一处必须同步另一处
const THEMES: [&str; 6] = ["forest", "indigo", "ocean", "violet", "amber", "rose"];
const MODES: [&str; 3] = ["light", "dark", "auto"];

/// `bool` 的 `serde` 默认值是 `false`，行为偏好里有两项必须默认 `true`
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    pub theme: String,
    pub mode: String,
    pub material: bool,
    /// 没有材质时是否仍让窗口透出桌面，并带模糊。
    ///
    /// 和 `material` 是两件事：材质是 Mica（取样壁纸，不糊身后的窗口），
    /// 这一项是 Acrylic（真模糊）。后者 Win10 1809 起就有，走另一套接口。
    ///
    /// 必须带 `default`：老版本的 settings.json 里没有这个键，缺字段会让
    /// 整个结构解析失败，用户的主题和明暗会跟着被重置一遍。
    #[serde(default)]
    pub translucent: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "forest".into(),
            mode: "auto".into(),
            material: true,
            translucent: false,
        }
    }
}

impl Appearance {
    /// 把不认识的值归一成默认。
    ///
    /// 这个文件是给人看的，手改坏一个字段很常见；不能因为写错一个主题名
    /// 就让整个外观失效，更不能让程序起不来。
    fn normalize(&mut self) {
        if !THEMES.contains(&self.theme.as_str()) {
            self.theme = "forest".into();
        }
        if !MODES.contains(&self.mode.as_str()) {
            self.mode = "auto".into();
        }
    }
}

/// 行为偏好：启动、关闭、自启这些「程序怎么跑」的开关。
///
/// 全是布尔值，没有可归一的东西——写错一个 `"yes"` 会解析失败退回默认，
/// 与外观的处理一致，代价只是那一项悄悄回默认，不会连累整份文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Behavior {
    /// 开机自启。默认 `true`。
    ///
    /// 此前所有版本都在启动时无条件注册，升级上来的用户注册表里本来就是
    /// 开着的；这里若默认 `false`，开关会显示「关」而实际还在自启，等于骗人。
    #[serde(default = "default_true")]
    pub autostart: bool,
    /// 点关闭按钮时最小化到托盘，而不是退出进程。默认 `true`，与旧行为一致。
    ///
    /// 真正的退出走托盘菜单里的「退出」——定时提醒靠进程活着，随手关窗
    /// 就退出的话，用户设的提醒会跟着一起消失。
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// 手动启动时直接进托盘，不弹窗口。
    ///
    /// 只管手动启动；开机自启那一趟带着 `--hidden`，一律静默，与这项无关。
    #[serde(default)]
    pub start_minimized: bool,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            autostart: true,
            close_to_tray: true,
            start_minimized: false,
        }
    }
}

/// `settings.json` 的整体形状。
///
/// `appearance` 用 `flatten` 铺在根上：老文件里就是四个平铺的键，
/// 改成子对象需要一次迁移，而迁移是不可逆操作里最不值得为一个字段做的那种。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(flatten)]
    pub appearance: Appearance,
    /// 老文件里没有这个键，缺了就当默认，不必回写
    #[serde(default)]
    pub behavior: Behavior,
}

pub struct SettingsStore {
    path: PathBuf,
    /// 内存里的权威副本。
    ///
    /// 两半偏好写在同一个文件里，谁都不能只序列化自己那半——那样保存主题
    /// 会把行为设置抹掉。所以两边都改这一个副本，写盘时整份落下去。
    ///
    /// 顺带解决了并发：命令可能在不同线程上跑，锁住副本就不会出现
    /// 「A 读到旧文件、B 写完、A 又把旧的写回去」。
    value: Mutex<Settings>,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            value: Mutex::new(Settings::default()),
        }
    }

    /// 文件是否已经存在。
    ///
    /// 必须在 `load` **之前**问：`load` 读不到会顺手写一份默认的，问晚了
    /// 永远是 true。前端拿这个标志判断要不要把 localStorage 里的老值迁移进来。
    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// 读偏好。读不到或解析失败就用默认值，并立刻补一份到磁盘，
    /// 这样下次启动不用再猜，用户也能看到文件在哪儿、照着改。
    pub fn load(&self) -> Settings {
        let parsed = fs::read_to_string(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok());

        let settings = match parsed {
            Some(mut value) => {
                value.appearance.normalize();
                value
            }
            None => {
                let value = Settings::default();
                if let Err(err) = self.write(&value) {
                    log::warn!("写入默认设置失败：{err:#}");
                }
                value
            }
        };

        *self.value.lock().expect("设置锁已毒化") = settings.clone();
        settings
    }

    /// 当前偏好的快照。
    pub fn current(&self) -> Settings {
        self.value.lock().expect("设置锁已毒化").clone()
    }

    /// 只改外观那半，行为原样带走。
    pub fn set_appearance(&self, appearance: Appearance) -> Result<()> {
        let mut guard = self.value.lock().expect("设置锁已毒化");
        let previous = guard.appearance.clone();
        guard.appearance = appearance;

        if let Err(err) = self.write(&guard) {
            // 写不进去就把内存改回去，别让内存和磁盘从此各说一套：
            // 下次保存行为时会把这份没落盘的外观一起写下去，用户会看到
            // 一个自己没改过的主题。
            guard.appearance = previous;
            return Err(err);
        }
        Ok(())
    }

    /// 只改行为那半，外观原样带走。写失败同样回滚。
    pub fn set_behavior(&self, behavior: Behavior) -> Result<()> {
        let mut guard = self.value.lock().expect("设置锁已毒化");
        let previous = guard.behavior.clone();
        guard.behavior = behavior;

        if let Err(err) = self.write(&guard) {
            guard.behavior = previous;
            return Err(err);
        }
        Ok(())
    }

    /// 原子写：先落 `.tmp` 再 rename，避免断电留下半个文件。
    /// 写法与 `storage.rs` 一致，那边是任务数据，这边是偏好。
    fn write(&self, value: &Settings) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)
                .with_context(|| format!("创建设置目录失败：{}", dir.display()))?;
        }

        let json = serde_json::to_string_pretty(value)?;
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut file = fs::File::create(&tmp)
                .with_context(|| format!("创建临时文件失败：{}", tmp.display()))?;
            file.write_all(json.as_bytes()).context("写入设置失败")?;
            file.write_all(b"\n").ok();
            file.sync_all().context("同步设置文件失败")?;
        }
        fs::rename(&tmp, &self.path)
            .with_context(|| format!("替换设置文件失败：{}", self.path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_in(dir: &std::path::Path) -> SettingsStore {
        SettingsStore::new(dir.join("settings.json"))
    }

    #[test]
    fn missing_file_yields_defaults_and_writes_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());

        let value = store.load();
        assert_eq!(value.appearance.theme, "forest");
        assert_eq!(value.appearance.mode, "auto");
        assert!(value.appearance.material);
        assert!(!value.appearance.translucent);

        // 行为默认全开自启、关窗进托盘、不最小化启动：与改这版之前一致
        assert!(value.behavior.autostart);
        assert!(value.behavior.close_to_tray);
        assert!(!value.behavior.start_minimized);

        // 必须顺手把默认值落盘，否则每次启动都在「猜」
        assert!(dir.path().join("settings.json").is_file());
    }

    #[test]
    fn exists_is_false_until_load_writes_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());

        // 顺序很重要：前端靠「load 之前 exists() 为 false」判断这是首次生成
        assert!(!store.exists());
        store.load();
        assert!(store.exists());
    }

    #[test]
    fn unknown_values_fall_back_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // 故意缺 translucent：老版本的文件就长这样，不能整份丢
        fs::write(&path, r#"{"theme":"hight","mode":"dim","material":false}"#).unwrap();

        let value = store_in(dir.path()).load();
        assert_eq!(value.appearance.theme, "forest");
        assert_eq!(value.appearance.mode, "auto");
        // 能解析的字段要保留，不能整份丢掉
        assert!(!value.appearance.material);
        assert!(!value.appearance.translucent);
        // 老文件里没有 behavior，整段用默认，不能因为缺键就报错
        assert_eq!(value.behavior, Behavior::default());
    }

    #[test]
    fn corrupt_file_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ 这不是 json").unwrap();

        let value = store_in(dir.path()).load();
        assert_eq!(value.appearance.theme, "forest");
        assert!(value.appearance.material);
        assert_eq!(value.behavior, Behavior::default());
    }

    #[test]
    fn saved_value_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        store.load();

        store
            .set_appearance(Appearance {
                theme: "rose".into(),
                mode: "dark".into(),
                material: false,
                translucent: true,
            })
            .unwrap();
        store
            .set_behavior(Behavior {
                autostart: false,
                close_to_tray: false,
                start_minimized: true,
            })
            .unwrap();

        // 换一个 store 从磁盘读，确认真的落下去了而不是只在内存里
        let back = store_in(dir.path()).load();
        assert_eq!(back.appearance.theme, "rose");
        assert_eq!(back.appearance.mode, "dark");
        assert!(!back.appearance.material);
        assert!(back.appearance.translucent);
        assert_eq!(
            back.behavior,
            Behavior {
                autostart: false,
                close_to_tray: false,
                start_minimized: true,
            }
        );
    }

    /// 两半偏好共用一个文件，任何一半的保存都不能把另一半抹掉。
    /// 这是这个结构最容易悄悄坏掉的地方，所以两个方向各测一次。
    #[test]
    fn saving_one_half_keeps_the_other() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        store.load();

        store
            .set_behavior(Behavior {
                autostart: false,
                close_to_tray: false,
                start_minimized: true,
            })
            .unwrap();
        store.set_appearance(Appearance::default()).unwrap();

        let back = store_in(dir.path()).load();
        assert_eq!(back.appearance.theme, "forest");
        assert!(!back.behavior.autostart, "保存外观不该重置行为偏好");
        assert!(back.behavior.start_minimized);

        store
            .set_appearance(Appearance {
                theme: "ocean".into(),
                ..Appearance::default()
            })
            .unwrap();
        store.set_behavior(Behavior::default()).unwrap();

        let back = store_in(dir.path()).load();
        assert_eq!(back.behavior, Behavior::default());
        assert_eq!(back.appearance.theme, "ocean", "保存行为不该重置外观偏好");
    }

    /// 文件是给人手改的，形状也要当成接口：外观四个键在根上，行为在子对象里。
    #[test]
    fn json_shape_is_stable() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let value = store.load();
        let raw = fs::read_to_string(dir.path().join("settings.json")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();

        for key in ["theme", "mode", "material", "translucent"] {
            assert!(parsed.get(key).is_some(), "外观字段 {key} 应当在根上");
        }
        assert!(parsed["behavior"].is_object(), "行为偏好应当在 behavior 子对象里");
        assert_eq!(value.appearance.theme, "forest");
    }
}
