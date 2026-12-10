# Todo

一个极简的桌面待办应用。Tauri v2 + Vue 3 + Pinia，数据存成单个可读的 JSON 文件，
图标统一用 [Lucide](https://lucide.dev)（`@lucide/vue`）。

## 功能

- 新增任务：输入框回车或点「添加」，输入框保持焦点，可以连续录入
- 行内改标题：双击标题进入编辑，Enter 保存，Esc 放弃
- 勾选完成：点击左侧方框切换，未完成的排在前面
- 删除任务：任务行上点右键选「删除」，误删用 `Ctrl+Z` 撤回
- 优先级：点击标题左侧的圆点循环切换 高 / 普通 / 低
- 标签：点行尾的标签图标编辑，空格或逗号分隔；点标签名只看这个标签，点右侧的叉移除
- 截止日期：点日历图标选择，过期未完成的会标红。**只设截止日期也行，当天 9:00 会提醒一次**
- 提醒：点时钟图标选时刻，可以是「一次」也可以是「每天」。当天错过的会在下次启动时补发，改了时刻会重新提醒
- 拖拽排序：拖动行首的手柄，同组内调整顺序并持久化；把任务拖到侧边栏的列表上则是换列表
- 右键菜单：任务行上点右键，可以「移动到」别的列表或删除。删除只放在这里——
  它的频率低、后果重，不值得在行尾常驻一个按钮
- 多列表：侧边栏可新建、重命名、删除列表；删列表时任务退回默认清单
- 搜索：匹配标题与标签，可与三态过滤叠加
- 清除已完成：底部按钮，点两次才真的清掉，`Ctrl+Z` 可撤销
- 撤销 / 重做：`Ctrl+Z` / `Ctrl+Shift+Z`，50 步
- 托盘常驻：关窗不退出，缩到托盘继续守着提醒；也可以在设置里改成关窗即退出
- 设置页：标题栏右上角的齿轮进入，外观、行为与应用更新集中在一处，`Esc` 返回
- 行为设置：开机自启可关、关窗是缩到托盘还是退出、启动时是否直接进托盘
- 应用内更新：点「检查更新」弹窗展示新版本与更新内容，可下载、可取消，装完自动重启
- 自动保存：任何改动立即写入磁盘，不需要手动保存
- 深色模式：跟随系统设置

## 开发

```bash
pnpm install
pnpm tauri dev
```

首次运行会编译 Tauri 依赖，约 1–4 分钟。之后改前端是秒级热更新。

只想调界面、不想等 Rust 编译时，可以直接跑 `pnpm dev` 打开 `http://localhost:1420`。
此时没有 Tauri 运行时，`api.ts` 会自动降级到内存假数据，交互完整但不能持久化。

## 构建

```bash
pnpm tauri build
```

产物在 `src-tauri/target/release/bundle/nsis/`（安装器，可选简体中文 / English）与
`src-tauri/target/release/todo.exe`（免安装版）。打包前会先跑 `pnpm build`，含 `vue-tsc` 类型检查。

`createUpdaterArtifacts` 打开后，**本地打包也必须带签名私钥**，否则 `tauri build` 会直接失败：

```bash
TAURI_SIGNING_PRIVATE_KEY=.tauri/todo.key pnpm tauri build
```

私钥放在仓库根的 `.tauri/todo.key`（已进 `.gitignore`），公钥抄在 `tauri.conf.json` 的
`plugins.updater.pubkey` 里。换机器或重新生成密钥时两边必须一起换，否则老版本校验不过新包。

## 发布

CI 在 `.github/workflows/build.yml`，只跑 Windows —— 这是唯一的目标平台。Release 说明不是手写的，
而是从 `CHANGELOG.md` 里取 tag 对应的版本章节，所以发版前要按顺序做三件事：

1. 在 `CHANGELOG.md` 顶部新增一节 `## [x.y.z] - YYYY-MM-DD`，内容按 `新增 / 变更 / 修复` 归好类
2. 把版本号改成同一个 `x.y.z`，三处都要改：`package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`
3. `git tag vx.y.z && git push origin vx.y.z`

CI 会跑数据层单测、校验 tag 与 `tauri.conf.json` 的 `version` 一致、从 `CHANGELOG.md` 取说明
（取不到直接失败）、打包，并创建一个 **Draft** Release 把安装包挂上去。草稿要自己点发布，
不会直接对用户可见。

应用内更新读的是 `https://github.com/GuoJikun/todo/releases/latest/download/latest.json`，
这个地址只认**已发布**的最新 Release：草稿没点发布会一直查不到新版本。

首次配置（只需一次）：把 `.tauri/todo.key` 的内容整段存进仓库 Secrets 的
`TAURI_SIGNING_PRIVATE_KEY`（`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` 可留空，密钥没设密码）。
丢了私钥就再也签不出老用户能验过的包，只能让所有人手动重装。

另一个触发方式是 Actions 页面的 `Run workflow`：只打包，产物留在本次运行的 artifacts 里，
适合验证「换台机器能不能编过」，不碰 Release。

`CHANGELOG.md` 缺版本章节时 CI 会报 `CHANGELOG.md 里没有 ## [x.y.z] 这一节` —— 这是故意的，
宁可让发版停一下，也别发一个没有说明的版本。

## 测试

```bash
cd src-tauri && cargo test          # 数据层、存储层与提醒调度
pnpm test                          # 前端 store 的单测（vitest）
pnpm build                         # 含 vue-tsc 类型检查
```

前端只测 store——撤销重做、清已完成、标签清理、uuid 生成这些纯逻辑都在那儿，
组件里剩下的是布局，人工点一遍比断言更划算。用例在 `src/stores/todo.spec.ts`。

## 数据位置

```
<安装目录>\settings.json            # 外观与行为偏好
<安装目录>\data\tasks.json
<安装目录>\data\tasks.json.v2-<时间戳>   # 从旧格式升级时留的原始副本
<安装目录>\data\reminders.json    # 提醒去重记录，与任务分开存
<安装目录>\logs\todo.log          # 日志，1MB × 5 个滚动
```

数据跟着程序走：整个安装目录拷到别处即可继续用。装到 `Program Files` 这类只读位置时，
`data/`、`logs/` 与 `settings.json` 会退回 `%APPDATA%\com.todo.desktop\` 与 `%LOCALAPPDATA%\com.todo.desktop\logs\`。

`settings.json` 放在根目录而不是 `data/` 里，因为它是配置不是数据，随时可以打开改：改坏了只是
回默认值，程序不会起不来。它由 Rust 在建窗口前读取，通过初始化脚本注入前端，所以首屏就是你
选的那套配色，不会先闪一下默认色。

外观那几个键平铺在根上，行为偏好收在 `behavior` 里：

```json
{
  "theme": "forest",
  "mode": "auto",
  "material": true,
  "translucent": false,
  "behavior": {
    "autostart": true,
    "closeToTray": true,
    "startMinimized": false
  }
}
```

两半共用一个文件，所以任何一半的保存都只改自己那部分、写盘时整份落下——
手改 `behavior` 不会被界面改主题的顺手操作抹掉。

卸载时 `data/` 会保留——安装器的卸载段逐个删文件后只尝试删空目录，非空目录删不掉。

直接编辑这个文件是安全的，程序只会在下次启动时读取。若文件损坏无法解析，程序会把原文件
重命名为 `tasks.json.corrupt-<时间戳>` 保留下来，然后以空列表启动，并在界面底部提示。

`reminders.json` 单独存在是有意的：前端是任务数据的权威，Rust 若把"今天提醒过了"写进
`Task` 字段，下一次前端保存就会覆盖回去，同一条提醒会被反复弹出。它的键是任务 id，
值是**已提醒过的目标时刻**（绝对 Unix 秒）——单次、每日、截止日兜底三种提醒都归到
同一个数上，改了时刻自然就是另一个时刻，会重新提醒。

任务 id 用 uuid 而不是自增数字，就是为了不让这个文件反过来坑到任务：自增 id 删掉一条
再新建会被复用，新任务于是继承了旧任务「今天已经提醒过」的记录，当天什么都不弹。

## 结构

```
src/                     Vue 前端
  main.ts                组合根：装配 pinia 插件、按序初始化各偏好模块
  App.vue                根组件
  constants.ts           前端与 Rust 共用的固定值（默认清单 id、截止日提醒时刻）
  env.d.ts               vite/client、*.vue、__TODO_BOOT__ 的全局声明

  api/                   与 Rust 的唯一边界，出现 invoke 的只能在这里
    ipc.ts               跑没跑在 Tauri 里、mock 用的延时与深拷贝
    tasks.ts             load_tasks / save_state
    preferences.ts       save_appearance / save_behavior
    window.ts            window_material_supported / set_window_backdrop
    update.ts            更新检查、下载、取消、安装与进度事件
    mock.ts              浏览器里跑 dev 时的内存实现与种子数据

  stores/                任务与列表：唯一进撤销栈、唯一写 tasks.json 的状态
    todo.ts              状态权威：任务、列表、过滤、撤销栈
    persist.ts           Pinia 插件，数据一变就交给 Rust 落盘

  preferences/           设备级偏好与窗口行为（不进撤销栈，不写 tasks.json）
    theme.ts             主题色 / 明暗，写到 <html> 的两个 data 属性
    material.ts          窗口背衬的实际状态与开关（Mica / 纯透明）
    behavior.ts          自启、关窗动作、启动时最小化（由 Rust 兑现）

  update/index.ts        更新弹窗的状态机（IPC 在 api/update.ts）

  types/
    task.ts              Task / TaskList / Filter / Counts / Snapshot
    boot.ts              启动快照，能在测试里构造
    index.ts             跨层共享类型的统一出口
  utils/
    dialog-modal.ts      模态弹窗共用行为：锁滚动、Tab 环、焦点归还
    time.ts              startOfDay / nowSecs
  styles/style.css       全局变量、布局与组件样式
  styles/dialog.css      弹窗外壳（遮罩 / 卡片 / 标题 / 按钮排）
  composables/useIme.ts  输入法回车穿透的三道防线
  components/
    Sidebar.vue          列表导航
    TaskInput.vue        新建任务
    FilterBar.vue        三态过滤 + 搜索
    TaskRow.vue          单行：勾选、优先级、标题、标签、日期、提醒、拖拽
    ContextMenu.vue      右键菜单：移动到其他列表 / 删除
    SettingsPage.vue     设置页外壳：返回按钮 + 分组
    AppearanceSettings.vue  外观：明暗、主题色、Mica
    BehaviorSettings.vue 行为：开机自启、关窗动作、启动时最小化
    UpdateSettings.vue   版本号与「检查更新」入口
    UpdateDialog.vue     更新弹窗：检查 / 下载进度 / 安装
src-tauri/src/
  commands.rs            前端能调用的全部 #[tauri::command]，前后端边界
  model.rs               Task / TaskList / Store 与 normalize 规范化
  storage.rs             原子写、损坏回退
  settings.rs            外观与行为偏好读写（settings.json），读不到写默认
  reminder.rs            提醒轮询，已提醒记录单独存盘
  material.rs            Windows 11 Mica 的三层调用与版本判定
  update.rs              检查 / 下载 / 取消 / 安装，进度经事件推给弹窗
  release_notes.rs       Release 正文 Markdown → 只读安全 HTML
  lib.rs                 启动装配：插件、日志、托盘、窗口、事件
```

设计上的一个约定：**前端是状态的唯一权威，Rust 只负责把整份数据安全地写进磁盘**。
所以 `save_state` 是全量覆盖，并且任务与列表必须一起提交——两者有引用关系，
分开存会出现"任务指向不存在列表"的中间态。

分层只看一条：**函数体里有没有 `invoke`**。有就只能放 `api/`；没有但要落用户数据
就是 `stores/`；改的是 DOM、注册表或窗口就归 `preferences/`。视图层只读这三层，
不直接发命令。`types/` 只放被两层以上引用的类型，常量在 `constants.ts` 而不在
`types/` 里——类型跟着 Rust 走，常量跟着界面约定走，是两件事。

## 键盘与鼠标

| 操作 | 作用 |
| --- | --- |
| `Enter` | 提交输入 / 保存正在编辑的标题或标签 |
| `Esc` | 清空输入框 / 放弃编辑 / 退出设置页 |
| `Ctrl+Z` | 撤销（在输入框内则撤回文字） |
| `Ctrl+Shift+Z` 或 `Ctrl+Y` | 重做 |
| 双击标题 | 进入编辑 |
| 拖动行首手柄 | 调整同组内的顺序 |
| 双击列表名 | 重命名列表 |
| 右键任务行 | 移动到其他列表 / 删除 |
