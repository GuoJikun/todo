# Todo

一个极简的桌面待办应用。Tauri v2 + Vue 3 + Pinia，数据存成单个可读的 JSON 文件，
图标统一用 [Lucide](https://lucide.dev)（`@lucide/vue`）。

## 功能

- 新增任务：输入框回车或点「添加」，输入框保持焦点，可以连续录入
- 行内改标题：双击标题进入编辑，Enter 保存，Esc 放弃
- 勾选完成：点击左侧方框切换，未完成的排在前面
- 删除任务：鼠标移到某行，右侧才出现删除按钮
- 优先级：点击标题左侧的圆点循环切换 高 / 普通 / 低
- 标签：点行尾的标签图标编辑，空格或逗号分隔，点标签本身可移除
- 截止日期：点日历图标选择，过期未完成的会标红
- 每日提醒：点时钟图标设定时间，到点弹系统通知；当天错过的会在下次启动时补发，改了时刻会重新提醒
- 拖拽排序：拖动行首的手柄，同组内调整顺序并持久化
- 多列表：侧边栏可新建、重命名、删除列表；删列表时任务退回默认清单
- 搜索：匹配标题与标签，可与三态过滤叠加
- 撤销 / 重做：`Ctrl+Z` / `Ctrl+Shift+Z`，50 步
- 托盘常驻：关窗不退出，缩到托盘继续守着提醒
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

## 发布

CI 在 `.github/workflows/build.yml`，只跑 Windows —— 这是唯一的目标平台。Release 说明不是手写的，
而是从 `CHANGELOG.md` 里取 tag 对应的版本章节，所以发版前要按顺序做三件事：

1. 在 `CHANGELOG.md` 顶部新增一节 `## [x.y.z] - YYYY-MM-DD`，内容按 `新增 / 变更 / 修复` 归好类
2. 把版本号改成同一个 `x.y.z`，三处都要改：`package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`
3. `git tag vx.y.z && git push origin vx.y.z`

CI 会跑数据层单测、校验 tag 与 `tauri.conf.json` 的 `version` 一致、从 `CHANGELOG.md` 取说明
（取不到直接失败）、打包，并创建一个 **Draft** Release 把安装包挂上去。草稿要自己点发布，
不会直接对用户可见。

另一个触发方式是 Actions 页面的 `Run workflow`：只打包，产物留在本次运行的 artifacts 里，
适合验证「换台机器能不能编过」，不碰 Release。

`CHANGELOG.md` 缺版本章节时 CI 会报 `CHANGELOG.md 里没有 ## [x.y.z] 这一节` —— 这是故意的，
宁可让发版停一下，也别发一个没有说明的版本。

## 测试

```bash
cd src-tauri && cargo test          # 数据层与存储层单测
pnpm build                       # 含 vue-tsc 类型检查
```

## 数据位置

```
<安装目录>\settings.json            # 外观偏好：主题、明暗、Mica 开关
<安装目录>\data\tasks.json
<安装目录>\data\reminders.json    # 提醒去重记录，与任务分开存
<安装目录>\logs\todo.log          # 日志，1MB × 5 个滚动
```

数据跟着程序走：整个安装目录拷到别处即可继续用。装到 `Program Files` 这类只读位置时，
`data/`、`logs/` 与 `settings.json` 会退回 `%APPDATA%\com.todo.desktop\` 与 `%LOCALAPPDATA%\com.todo.desktop\logs\`。

`settings.json` 放在根目录而不是 `data/` 里，因为它是配置不是数据，随时可以打开改：改坏了只是
回默认值，程序不会起不来。它由 Rust 在建窗口前读取，通过初始化脚本注入前端，所以首屏就是你
选的那套配色，不会先闪一下默认色。

卸载时 `data/` 会保留——安装器的卸载段逐个删文件后只尝试删空目录，非空目录删不掉。

直接编辑这个文件是安全的，程序只会在下次启动时读取。若文件损坏无法解析，程序会把原文件
重命名为 `tasks.json.corrupt-<时间戳>` 保留下来，然后以空列表启动，并在界面底部提示。

`reminders.json` 单独存在是有意的：前端是任务数据的权威，Rust 若把"今天提醒过了"写进
`Task` 字段，下一次前端保存就会覆盖回去，同一条提醒会被反复弹出。

## 结构

```
src/                     Vue 前端
  stores/todo.ts         状态权威：任务、列表、过滤、撤销栈
  stores/persist.ts      Pinia 插件，数据一变就交给 Rust 落盘
  api.ts                 invoke 封装，唯一的前后端边界
  theme.ts               主题色 / 明暗偏好，写到 <html> 的两个 data 属性
  material.ts            Mica 的实际生效状态与开关
  composables/useIme.ts  输入法回车穿透的三道防线
  components/
    Sidebar.vue          列表导航
    TaskInput.vue        新建任务
    FilterBar.vue        三态过滤 + 搜索
    TaskRow.vue          单行：勾选、优先级、标题、标签、日期、提醒、拖拽
src-tauri/src/
  commands.rs            前端能调用的全部 #[tauri::command]，前后端边界
  model.rs               Task / TaskList / Store 与 normalize 规范化
  storage.rs             原子写、损坏回退
  settings.rs            外观偏好读写（settings.json），读不到写默认
  reminder.rs            提醒轮询，已提醒记录单独存盘
  material.rs            Windows 11 Mica 的三层调用与版本判定
  lib.rs                 启动装配：插件、日志、托盘、窗口、事件
```

设计上的一个约定：**前端是状态的唯一权威，Rust 只负责把整份数据安全地写进磁盘**。
所以 `save_state` 是全量覆盖，并且任务与列表必须一起提交——两者有引用关系，
分开存会出现"任务指向不存在列表"的中间态。

## 键盘与鼠标

| 操作 | 作用 |
| --- | --- |
| `Enter` | 提交输入 / 保存正在编辑的标题或标签 |
| `Esc` | 清空输入框 / 放弃编辑 |
| `Ctrl+Z` | 撤销（在输入框内则撤回文字） |
| `Ctrl+Shift+Z` 或 `Ctrl+Y` | 重做 |
| 双击标题 | 进入编辑 |
| 拖动行首手柄 | 调整同组内的顺序 |
| 双击列表名 | 重命名列表 |
