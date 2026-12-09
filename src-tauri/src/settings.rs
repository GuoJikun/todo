//! 外观偏好：安装目录根下的 `settings.json`。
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

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// 与 `src/theme.ts` 的 `THEMES` 一一对应，改一处必须同步另一处
const THEMES: [&str; 6] = ["forest", "indigo", "ocean", "violet", "amber", "rose"];
const MODES: [&str; 3] = ["light", "dark", "auto"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    pub theme: String,
    pub mode: String,
    pub material: bool,
    /// 没有材质时是否仍让窗口透出桌面。
    ///
    /// 和 `material` 是两件事：材质是 DWM 画的一层背衬，纯透明只是把
    /// WebView2 的底色清掉。后者不需要任何系统接口，Win10 上也能用。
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

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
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
    pub fn load(&self) -> Appearance {
        let parsed = fs::read_to_string(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Appearance>(&raw).ok());

        match parsed {
            Some(mut value) => {
                value.normalize();
                value
            }
            None => {
                let value = Appearance::default();
                if let Err(err) = self.save(&value) {
                    log::warn!("写入默认外观设置失败：{err:#}");
                }
                value
            }
        }
    }

    /// 原子写：先落 `.tmp` 再 rename，避免断电留下半个文件。
    /// 写法与 `storage.rs` 一致，那边是任务数据，这边是偏好。
    pub fn save(&self, value: &Appearance) -> Result<()> {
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
        assert_eq!(value.theme, "forest");
        assert_eq!(value.mode, "auto");
        assert!(value.material);
        assert!(!value.translucent);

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
        assert_eq!(value.theme, "forest");
        assert_eq!(value.mode, "auto");
        // 能解析的字段要保留，不能整份丢掉
        assert!(!value.material);
        assert!(!value.translucent);
    }

    #[test]
    fn corrupt_file_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ 这不是 json").unwrap();

        let value = store_in(dir.path()).load();
        assert_eq!(value.theme, "forest");
        assert!(value.material);
    }

    #[test]
    fn saved_value_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let value = Appearance {
            theme: "rose".into(),
            mode: "dark".into(),
            material: false,
            translucent: true,
        };

        store.save(&value).unwrap();
        let back = store.load();
        assert_eq!(back.theme, "rose");
        assert_eq!(back.mode, "dark");
        assert!(!back.material);
        assert!(back.translucent);
    }
}
