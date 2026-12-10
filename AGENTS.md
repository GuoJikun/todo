# AGENTS.md

本项目的开发约定，供人和 AI 助手共同遵守。

## 提交信息规范（Angular）

所有提交信息遵循 [Angular Commit Message Format](https://github.com/angular/angular/blob/main/contributing-docs/commit-message-guidelines.md)。

### 格式

```
<type>(<scope>): <subject>

<body>

<footer>
```

- header 必填，`subject` 不超过 50 字符，结尾不加句号
- `scope` 可选，用括号包裹
- `body` 与 `footer` 可选；`body` 每行不超过 72 字符，写「为什么」而不是「做了什么」
- 破坏性变更在 `footer` 写 `BREAKING CHANGE: <说明>`，或在 type 后加 `!`

### type

| type | 用途 |
| --- | --- |
| feat | 新增功能 |
| fix | 修复缺陷 |
| docs | 文档 |
| style | 仅格式，不影响逻辑 |
| refactor | 重构，不改变外部行为 |
| perf | 性能优化 |
| test | 测试 |
| build | 构建系统或依赖 |
| ci | CI 配置 |
| chore | 杂项，不影响源码与测试 |
| revert | 回滚 |

### scope

用在本项目的固定取值：

| scope | 范围 |
| --- | --- |
| ui | Vue 组件与样式 |
| store | Pinia 状态 |
| api | 前后端边界 |
| storage | Rust 存储层 |
| model | Rust 数据模型 |
| reminder | 提醒调度 |
| tray | 托盘与窗口行为 |
| deps | 依赖 |
| release | 版本号与 CHANGELOG |
| docs | 文档 |

### subject 语言

中文，祈使句，描述结果而非过程。

```
feat(ui): 任务行支持双击改标题
fix(storage): 修复并发写入导致的数据交错
docs: 补充托盘常驻的行为说明
refactor(store): 把可见列表抽成 getter
chore(deps): 升级 @lucide/vue 到 1.89.0
```

### 示例

带 body 与 footer：

```
fix(reminder): 修正跨午夜的提醒窗口计算

按分钟取模计算经过时间时，目标时刻在次日会得到负值，
导致 23:59 的提醒在次日 00:03 被判定为未到点。

Closes #12
```

破坏性变更：

```
feat(model)!: 任务 id 改用 uuid

自增 id 在多设备同步时会冲突，改为 uuid。

BREAKING CHANGE: tasks.json 的 version 升到 2，旧版应用无法读取
```

## 项目约定

- 技术栈：Tauri v2 + Vue 3（`<script setup>`）+ TypeScript + Pinia
- **包管理器统一用 pnpm**，不要用 npm 或 yarn。`pnpm-lock.yaml` 是唯一锁文件，`package-lock.json` 与 `yarn.lock` 已在 `.gitignore` 里挡住
- **前端是状态的唯一权威**，Rust 只负责存储与提醒调度，不承担 CRUD
- 前端按职责分层，判断只看一条：函数体里有没有 `invoke`。有就只能放 `api/`（一个文件对应 `commands.rs` 里的一组命令，`api/ipc.ts` 放边界层的公共零件）；用户数据进 `stores/`；改 DOM / 注册表 / 窗口的进 `preferences/`。`components/` 与 `composables/` 只读这三层，不直接发命令。`types/` 只放被两层以上引用的类型（`types/index.ts` 是统一出口），常量在 `constants.ts`。`main.ts` 是组合根，留在 `src/` 根上
- 前端单测用 vitest，只测 store 的纯逻辑（`src/stores/todo.spec.ts`），不测组件。改 store 的 action 要顺手补用例，尤其是「没变化时不压撤销栈」「数组引用必须整体替换」这两类不变量
- 数据文件：`<安装目录>\data\tasks.json`，可读、可手工编辑。装到只读位置（如 `Program Files`）时退回 `%APPDATA%\com.todo.desktop\tasks.json`；从旧位置首次启动会复制一份过来，旧文件保留不删
- 任务 id 是 uuid，列表 id 仍是数字（`0` 是「默认清单」的哨兵值，不是记录）。别把任务 id 改回自增数字：它会留在 `reminders.json` 里七天，id 复用会让新任务继承旧的「已提醒」记录
- 提醒时刻存**绝对 Unix 秒**，配 `repeat` 区分单次与每日；「只设了截止日期」的兜底提醒由 `reminder::target_at` 现算，不写进数据。去重键是「任务 id + 目标时刻」，改判重逻辑先看这里
- 数据格式升级走 `storage::load` 的值级迁移（先 `serde_json::Value` 改写、再反序列化），迁移前必须把原文件复制成 `tasks.json.v<旧版本>-<时间戳>`。别只加 `serde(default)`——类型变了的字段读不出来
- 颜色一律走 CSS 变量，组件里不写死色值。新增一套主题只需三步：`src/styles/style.css` 里加一条 `:root[data-theme="x"]` 设 `--accent-h` / `--accent-c`，`src/preferences/theme.ts` 的 `THEMES` 加一项，`index.html` 内联脚本的主题白名单加同 id
- 外观偏好（主题 / 明暗 / Mica 开关 / 窗口透明）：`<安装目录>\settings.json`，放在根目录而不是 `data/`，因为它是可以手工改的配置。Rust 在建窗口前读好，用 `initialization_script` 注入 `window.__TODO_BOOT__`，`index.html` 内联脚本同步读它，所以首帧就是对的颜色；改值走 `save_appearance` 命令，不写 localStorage。读不到或解析失败就写一份默认值
- 行为偏好（开机自启 / 关窗动作 / 启动时最小化）也在这个文件里，收在 `behavior` 子对象下；外观那四个键仍平铺在根上，靠 `#[serde(flatten)]` 保持老文件不用迁移。两半共用一个文件，所以 `SettingsStore` 在内存里持一份完整副本，`set_appearance` / `set_behavior` 各改一半、写盘时整份落下——**别让任何一个命令只序列化自己那半**，那会把另一半抹成默认值（有单测 `saving_one_half_keeps_the_other` 守着）
- 开机自启的事实存在注册表里，「文件是意图、注册表是事实」：`apply_autostart` 在启动时和保存时各对一次，两边不一致就按文件改注册表。写注册表失败要把错误交给设置页、让开关退回去，不能只记日志——显示「已开启」而实际没开启，用户只能等某天发现程序没自己起来。debug 构建一律不碰注册表（注册的是 `target/debug` 的 exe），此时开关禁用
- 关窗行为读一次 `behavior.close_to_tray`：进托盘就 `prevent_close` + `hide` + 存盘，退出就 `save_now` 后 `app.exit(0)`。别把默认值改成「退出」——定时提醒靠进程活着
- 窗口底色的合成只有一处：`material::apply`。规则是「材质生效优先，其次纯透明，都不开才恢复不透明」。别把材质和透明拆成两个命令，它们都在动 WebView2 的底色，拆开关材质的那条分支会把透明一起打死。纯透明不依赖 DWM，Win10 上也能用
- 窗口在 `lib.rs` 里用 `WebviewWindowBuilder` 建，不写进 `tauri.conf.json`：需要 `initialization_script` 注入首屏快照，并且要用 `visible(false)` 建、把 Mica 设好之后再 `show`。别把材质改回「前端加载完再调命令」，那会先出现一帧没有背衬的透明窗口
- webview 自带的右键菜单（「刷新 / 另存为 / 打印 / 检查」）在建完窗口后由 `context_menu.rs` 关掉，靠的是 `ICoreWebView2Settings::AreDefaultContextMenusEnabled = false`：wry 的默认值是开的，Tauri 配置里又没有这个开关，只能自己拿 controller 改。要加应用自己的右键菜单，先从这里撤掉，别指望页面里挡 `contextmenu` 事件能挡住它
- 设置页整块接管内容区（`App.vue` 里 `v-if` 切走主界面），不做浮层：`SettingsPage.vue` 只管分组骨架，外观控件在 `AppearanceSettings.vue`，更新在 `UpdateSettings.vue`，新增设置项按「`settings-section` + `settings-card`」往里加
- 应用内更新走 `tauri-plugin-updater` 的 **Rust API**（`src-tauri/src/update.rs`，命令 `check_update` / `download_update` / `cancel_update_download` / `install_update`），不走前端插件包：只有后端持有 `Update` 句柄，才能把下载进度推给弹窗、并且真的取消下载。前端 `src/update/index.ts` 只是状态机（IPC 在 `src/api/update.ts`），界面是 `UpdateDialog.vue`，弹窗外壳复用 `styles/dialog.css` 与 `utils/dialog-modal.ts`
- 更新说明不能直接塞进 `v-html`：`release_notes.rs` 自己拼 HTML，文本全转义、链接只留文字、图片和原始 HTML 丢弃。要加富文本能力先想一遍「远端内容能不能注入页面」
- 更新配置：endpoint 与公钥在 `tauri.conf.json` 的 `plugins.updater`；私钥在 `.tauri/todo.key`（已 gitignore，同时要配到 GitHub Secrets 的 `TAURI_SIGNING_PRIVATE_KEY`）。`bundle.createUpdaterArtifacts` 打开后本地打包也必须带这个环境变量，否则 `tauri build` 直接失败。检查读的是 `releases/latest/download/latest.json`，只认已发布的 Release，草稿不算
- CI 分两条：`check.yml` 在 push 到 `main` 和每个 PR 上跑检查（`pnpm test` → `pnpm build` → clippy → `cargo test`），`build.yml` 只在打 tag 时打包发布。新增的检查项加到 `check.yml`，别加回 `build.yml`——打包少等一分钟都是赚的，而且那边 tag 很少触发，起不到拦截作用
- 提交前必须通过：

```bash
pnpm test              # 前端 store 单测
pnpm build             # 含 vue-tsc --noEmit
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test
```
