# UI 设计规范与组件层方案

本文档回答两个问题：这套界面依据什么规范做，以及在此基础上用哪些库、怎么接。

适用前提：Tauri v2 + Vue 3 桌面应用，界面全部由 web 实现，不使用原生菜单，未来可能上 macOS / Linux。

---

## 0. 结论

| 层 | 取什么 | 不取什么 |
| --- | --- | --- |
| 设计规范 | Material Design 3 的 **token 结构与状态层规则** | 它的视觉风格（紫色调、圆润几何） |
| 组件行为 | Reka UI 的**行为基元**，按需取三个 | 整体引入，或用 Tailwind 重写样式 |
| 样式 | 现有的 oklch 变量体系，补角色层与层级变量 | Tailwind / shadcn-vue 的 class 体系 |
| 平台 | 视觉统一，行为分叉 | 跟随某一家的原生视觉 |

核心判断：**跨平台桌面不该选一份平台规范，而应该自建 token 底座 + 独立定义桌面组件行为。** HIG 描述 macOS 惯例、Material 是 Android 优先、Fluent 是 Windows 原生视觉，三者互相冲突。硬套 HIG 到 Windows 上的结果是"看着像苹果但处处不原生"，比不做适配更糟。

---

## 1. 规范定位

### 1.1 三层模型

```
平台适配层      窗口控件 · 快捷键 · 字体 · 滚动条 · 材质降级   ← 按宿主平台变化
组件与模式层    表格 · 右键菜单 · 浮层 · 开关 · 命令面板        ← 桌面场景自定
设计 token 层   颜色角色 · 字号 · 间距 · 圆角 · 层级 · 动效      ← 跨平台一致
```

越往下越稳定，越往上越靠近平台方言。**只有最下层是"规范"，上面两层是"实现"。**

### 1.2 现有 token 盘点

`src/styles/style.css` 已经具备角色层的骨架，这部分不需要重做：

| 类别 | 已有 | 评价 |
| --- | --- | --- |
| 表面 | `--bg` `--surface` `--surface-hover` | 够用 |
| 文字 | `--text` `--text-muted` | 够用，缺 disabled |
| 边界 | `--border` | 够用 |
| 强调 | `--accent` `--accent-contrast` `--accent-soft` | 由 h/c 派生，是这套系统最正确的设计 |
| 语义 | `--danger` `--warn` `--low` | 够用 |
| 几何 | `--radius` `--font` | 够用 |

**缺的四类**，按重要性排序：

1. **层级（z-index）**。目前是硬编码：`ctx-backdrop: 49`、`ctx-menu: 50`、`dialog: 60`。浮层一多必然撞号。抽成变量：

   ```css
   --z-base: 0;
   --z-sticky: 10;
   --z-menu: 50;
   --z-tooltip: 55;   /* 高于菜单：右键菜单里也可能有 tooltip */
   --z-dialog: 60;
   --z-dialog-over: 70;
   ```

2. **阴影**。现在是 `rgb(0 0 0 / 18%)` 这类硬编码，深色主题下黑影几乎不可见。抽成三档：

   ```css
   --shadow-1: 0 1px 2px rgb(0 0 0 / 12%);
   --shadow-2: 0 8px 24px rgb(0 0 0 / 16%);
   --shadow-3: 0 24px 64px rgb(0 0 0 / 26%);
   ```

   深色主题（`[data-mode="dark"]`）里把透明度翻倍，否则浮层在深色底上会"飘"起来。

3. **状态色**。`:disabled` 现在各自写 `opacity: 0.5`，各处不一。统一成 `--disabled-opacity: 0.45` + `--text-disabled`。

4. **字号与间距阶梯**。现在散落 `11px` `12px` `13px`。抽 `--text-xs: 11px` / `--text-sm: 12px` / `--text-base: 13px` / `--text-lg: 15px`，间距抽 `--space-1..6`（4/8/12/16/24/32）。

### 1.3 状态层规则（M3 唯一值得照搬的东西）

同一个控件在 hover / active / focus / disabled 下，**颜色只能通过固定透明度叠加得到，不允许各自定色**。原因：主题有 6 套 × 2 种明暗，如果每个状态单独配色，就需要 48 组取值，必然漏。

规则：

| 状态 | 做法 |
| --- | --- |
| hover | 前景色 8% 叠加，或背景切到 `--surface-hover` |
| pressed | 前景色 12% 叠加 |
| focus | `2px` 的 `--accent` 外描边，`offset: 1px`（现状已对） |
| disabled | `--disabled-opacity`，且不响应 hover |

现有 `:focus-visible` 已经统一成 `outline: 2px solid var(--accent)`，这条保留。注意必须用 `:focus-visible` 而不是 `:focus`——桌面端鼠标点击弹出焦点环是明确的错误观感。

### 1.4 无障碍底线

按 WCAG 2.2 AA：

- 正文对比度 ≥ 4.5:1，大字与图形 ≥ 3:1。`--text-muted: #8b8b86` 在 `--bg: #fafaf9` 上约为 3.6:1，**只够做辅助文字，不能再低**
- 可点击区不小于 24×24（2.5.8）。`.tag-x` 里的 `X :size="9"` 视觉上是 9px，需要靠透明 padding 或 `::after` 撑到 24，否则就是达标线上下的状态
- 焦点必须可见，且不能有 `outline: none` 而无替代

---

## 2. 跨平台（全 web 桌面）

### 2.1 分工表

全 web 实现省掉了原生控件，但也把平台惯例的"免费赠品"变成了自己的债：

| 能力 | 原生免费 | 全 web 后 | 现状 |
| --- | --- | --- | --- |
| 窗口控件 | 系统绘制 | 自己画 `win-btn` | 已有，但是 Windows 布局 |
| 标题栏拖拽 | 系统 | `data-tauri-drag-region` | 已有 |
| 快捷键 | 平台统一 | 自己监听 | 已有，文案硬编码 `Ctrl` |
| 右键菜单 | 系统菜单 | 自己画 | 已有，缺键盘 |
| 浮层提示 | 系统 tooltip | 自己画 | **未做，靠 `title`** |

### 2.2 必须分叉的三处

1. **窗口控件位置**。macOS 在左上角圆形三键，Windows 在右上角方形。现在 `titlebar-actions` 写死在右侧。分叉方式：`usePlatform()` 返回 `isMac`，`titlebar` 加 `data-os` 属性，CSS 里用 `[data-os="mac"] .titlebar-actions { order: -1 }`。macOS 上还要把 `macOSPrivateApi` 或 `titleBarStyle: "Overlay"` 配上，否则红绿灯会被盖住。
2. **快捷键文案**。`title="撤销 (Ctrl+Z)"` 硬编码，macOS 上应为 `⌘Z`。抽 `utils/shortcut.ts`。
3. **材质**。`material::apply` 的 Mica 分支只在 Windows 11 有效，其他平台必须 fall through 到"毛玻璃"或"不透明"。这条现有实现是对的（材质优先，其次 Acrylic，都没有就不透明），保持不变。注意"透明"这一档已经改成 Acrylic（`DWMSBT_TRANSIENTWINDOW`，Win10 回落 `ACCENT_ENABLE_ACRYLICBLURBEHIND`），它**带模糊**——模糊只能由 DWM 合成，页面里没有"背后"这一层，CSS 的 `backdrop-filter` 抓不到桌面。

### 2.3 macOS 的最小原生菜单

这是全 web 实现**唯一无法绕过**的原生部分：macOS 的系统快捷键（`⌘C` `⌘V` `⌘Q` `⌘W`）绑定在菜单项的 key equivalent 上，不是键盘事件。完全无菜单时，用户连复制都做不到。

在 `lib.rs` 里加一个只含 Edit + App 的最小菜单即可，Windows / Linux 上不挂：

```rust
#[cfg(target_os = "macos")]
{
    let menu = MenuBuilder::new(app)
        .text("copy", "复制")
        .text("paste", "粘贴")
        .text("cut", "剪切")
        .text("select_all", "全选")
        .separator()
        .text("quit", "退出")
        .build()?;
    app.set_menu(menu)?;
}
```

这段不改变界面观感（macOS 菜单栏本来就常驻），但把系统级快捷键接了回来。

---

## 3. 组件层选型

### 3.1 为什么不引 Tailwind / shadcn-vue

现状：`style.css` 1532 行自洽的 CSS 变量体系，依赖只有 Vue + Pinia + Tauri API + lucide。

引入 shadcn-vue 的代价：

- shadcn 组件全部用 utility class 书写，原有手写 CSS 不会因此减少，只是多了一套并行的样式语言
- 它的语义变量是 `--background` / `--foreground` / `--primary` / `--ring`，与现有 `--bg` / `--text` / `--accent` 要做映射层
- 它是 `.dark` 类策略，本项目是 `[data-mode="dark"]` 属性策略，要么改机制要么加适配
- 它提供的 `data-table` / `form` / `chart` 这类重组件，todo 应用一个都用不上

净结果：两套变量 + 两套暗色开关 + 一层映射表。**代价大于收益。**

判定标准：当界面开始出现"表格 + 筛选 + 分页 + 复杂表单"这一整类中后台模式时，重新评估。顺序上先 Reka 后 shadcn 是顺向的（shadcn 本就构建在 Reka 之上），反过来把 Tailwind 深度耦合进去后想退，成本高得多。

### 3.2 Reka UI 的定位

`reka-ui@2.12.0`（原 radix-vue）。它输出**裸元素 + 行为逻辑**，不带任何样式，直接吃现有 CSS 变量，零冲突。职责边界只有三件事：

1. 键盘导航（方向键、Home/End、首字母跳转）
2. 焦点管理（打开落点、关闭归还、焦点陷阱）
3. aria 属性与浮层定位

**样式一行都不要它给。**

### 3.3 采用与不动清单

| 目标 | 现状 | 真实缺口 | 决定 |
| --- | --- | --- | --- |
| Tooltip | 原生 `title` | 延迟 1~2s、不可样式化、**键盘聚焦不显示** | **用 Reka** |
| 右键菜单 | 自绘，有遮罩/翻转/Esc | 方向键、Home/End、`Shift+F10` 唤出 | **自研补齐**，不换 |
| 开关 | `button[role=switch]` + `aria-checked` | 无 | **不动** |
| 弹窗 | `dialog-modal.ts` 手写焦点陷阱 | 无 | **不动** |

右键菜单不用 Reka 的原因：Reka 的 `ContextMenuRoot` 要求用它的 `ContextMenuTrigger` 包住触发行、由内部算坐标；而本项目是 App 层持有 `{x, y}` 的全局受控模式（`App.vue` 的 `menu` ref）。要换就得把 `lists`、`currentListId` 下沉进 `TaskRow`，代价大于补 40 行键盘逻辑。

---

## 4. 实施

### 4.1 依赖与装配

```bash
pnpm add reka-ui@2.12.0
```

`TooltipProvider` 全应用只需要一个，挂在 `App.vue` 最外层 `div.root` 之内：

```vue
<TooltipProvider :delay-duration="400">
  <div class="root"> ... </div>
</TooltipProvider>
```

`400ms` 是桌面端的合理值：鼠标停留这么久才弹出，说明是明确意图，不会随移动一路弹。

### 4.2 Tooltip

新建 `src/components/IconTip.vue`（纯展示组件，只读 `preferences/`，符合分层）：

```vue
<script setup lang="ts">
import { TooltipContent, TooltipPortal, TooltipRoot, TooltipTrigger } from "reka-ui";

defineProps<{ label: string; side?: "top" | "bottom" | "left" | "right" }>();
</script>

<template>
  <TooltipRoot>
    <TooltipTrigger as-child>
      <slot />
    </TooltipTrigger>
    <TooltipPortal>
      <TooltipContent class="app-tip" :side="side ?? 'top'" :side-offset="6">
        {{ label }}
      </TooltipContent>
    </TooltipPortal>
  </TooltipRoot>
</template>
```

两个关键点：

- **`as-child` 必须加**。它把 `aria-describedby` 和 `data-state` 挂到 slot 里那个真实 `<button>` 上，不额外包 div，因此不破坏现有 flex 布局和 `:focus-visible` 样式。
- **必须走 `TooltipPortal`**。否则会被 `.task-row`、设置页这类 `overflow: hidden` 的父容器裁掉。

样式进 `style.css`，全走现有变量：

```css
.app-tip {
  background: var(--surface);
  color: var(--text);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 4px 8px;
  font-size: var(--text-sm);
  line-height: 1.5;
  max-width: 260px;
  box-shadow: var(--shadow-2);
  z-index: var(--z-tooltip);
}
```

#### 用法约定：tooltip 与 aria-label 分工

这是最容易做错的地方。两者内容完全相同会导致屏幕阅读器念两遍。

| 属性 | 承载什么 | 例子 |
| --- | --- | --- |
| `aria-label` | **这是什么** | `aria-label="撤销"` |
| tooltip | **快捷键 + 补充说明** | `撤销 ⌘Z`、`截止 明天，当天 9:00 会提醒一次` |

#### 替换清单

删掉 `title`，换成 `<IconTip :label="...">` 包住原来的按钮：

| 文件 | 位置 | 替换后 |
| --- | --- | --- |
| `App.vue` | 设置 / 最小化 / 最大化 / 关闭 | 对应 aria-label 已有，`title` 直接删（最小化等无需 tooltip） |
| `App.vue` | 撤销 / 重做 | `` `撤销 ${mod("Z")}` `` / `` `重做 ${mod("Shift+Z")}` `` |
| `App.vue` | 清除已完成 | 现有长文案原样搬进 tooltip |
| `TaskRow.vue` | `.title` 的"双击修改，右键更多操作" | 原样搬入 |
| `TaskRow.vue` | `.tag-name`、`.tag-x`、`.chip-btn.due`、`.chip-btn.time`、`.prio`、`.icon-btn` | `dueHint` / `remindLabel` 已经是长句，迁过来正好（原生 title 长句在 Windows 上很难读） |
| `AppearanceSettings.vue` | 两个 `toggle-row` 与 `.swatch` | 三行说明文字搬入，`swatch` 的 `` `${theme.name} · ${theme.hint}` `` 搬入 |
| `UpdateSettings.vue` | 图标按钮 | 同上 |

**文字按钮不加 tooltip**（`text-btn` "清除已完成"除外——它的 tooltip 提供的是"可 Ctrl+Z 撤销"这条额外信息）。按钮自身文字已经说明用途，加了只是噪音。

一处副作用：窗口失焦时 tooltip 可能不消失。在 `App.vue` 挂 `window.addEventListener("blur")` 时给 `TooltipProvider` 换 `key` 强制重置。这是桌面端特有问题，浏览器里碰不到。

### 4.3 右键菜单：补齐键盘

改造 `ContextMenu.vue`，不动对外 props / emits（`App.vue` 侧零改动）。完整替换版：

```vue
<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import { Hash, Inbox, Trash2 } from "@lucide/vue";

import { DEFAULT_LIST_ID } from "../constants";
import type { TaskList } from "../types";

const props = defineProps<{
  x: number;
  y: number;
  lists: TaskList[];
  currentListId: number;
}>();

const emit = defineEmits<{
  "move-to": [listId: number];
  remove: [];
  close: [];
}>();

const box = ref<HTMLElement | null>(null);
const pos = ref({ left: props.x, top: props.y });
const items = ref<HTMLElement[]>([]);

/** 关闭后焦点要回到打开它的地方，否则键盘用户从标题栏重来 */
let restoreTo: HTMLElement | null = null;

const targets = computed(() =>
  [{ id: DEFAULT_LIST_ID, name: "默认清单", icon: Inbox }]
    .concat(props.lists.map((list) => ({ id: list.id, name: list.name, icon: Hash })))
    .filter((target) => target.id !== props.currentListId),
);

function setItem(el: unknown, index: number) {
  // v-for 卸载时回调会传 null，不挡掉会把数组打穿
  if (el instanceof HTMLElement) items.value[index] = el;
}

function focusAt(index: number) {
  items.value.at(index)?.focus();
}

function close() {
  emit("close");
}

function onViewportChange() {
  close();
}

function onKeyDown(event: KeyboardEvent) {
  const current = items.value.indexOf(document.activeElement as HTMLElement);
  const last = items.value.length - 1;

  switch (event.key) {
    case "ArrowDown":
      event.preventDefault();
      focusAt(current >= last || current < 0 ? 0 : current + 1);
      break;
    case "ArrowUp":
      event.preventDefault();
      focusAt(current <= 0 ? last : current - 1);
      break;
    case "Home":
      event.preventDefault();
      focusAt(0);
      break;
    case "End":
      event.preventDefault();
      focusAt(last);
      break;
    case "Tab":
      // 菜单不是 Tab 环的一部分：Tab 等于离开
      close();
      break;
    case "Escape":
      event.preventDefault();
      close();
      break;
  }
}

onMounted(async () => {
  // 必须在 focus 之前记：菜单一拿到焦点就找不到原来的位置了
  restoreTo = document.activeElement as HTMLElement | null;

  await nextTick();

  const el = box.value;
  if (el) {
    // 贴边右键时菜单会超出窗口，翻到鼠标左/上方
    const rect = el.getBoundingClientRect();
    const margin = 8;
    pos.value = {
      left: Math.max(margin, Math.min(props.x, window.innerWidth - rect.width - margin)),
      top: Math.max(margin, Math.min(props.y, window.innerHeight - rect.height - margin)),
    };
    focusAt(0);
  }

  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("resize", onViewportChange);
  window.addEventListener("wheel", onViewportChange, { passive: true });
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeyDown, true);
  window.removeEventListener("resize", onViewportChange);
  window.removeEventListener("wheel", onViewportChange);

  if (restoreTo?.isConnected && restoreTo !== document.body) {
    restoreTo.focus({ preventScroll: true });
  }
});
</script>
```

模板部分的三处改动：

```vue
<div ref="box" class="ctx-menu" role="menu" :style="{ left: `${pos.left}px`, top: `${pos.top}px` }" @contextmenu.prevent>
  <!-- 分组语义：menu 的直接子元素只应是 menuitem / group / separator -->
  <div role="group" aria-labelledby="ctx-move">
    <p id="ctx-move" class="ctx-label">移动到</p>

    <button
      v-for="(target, index) in targets"
      :key="target.id"
      :ref="(el) => setItem(el, index)"
      class="ctx-item"
      type="button"
      role="menuitem"
      @click="emit('move-to', target.id); emit('close')"
    >
      <component :is="target.icon" :size="13" :stroke-width="1.5" non-scaling-stroke />
      <span>{{ target.name }}</span>
    </button>
  </div>

  <div class="ctx-sep" role="separator" />

  <button
    :ref="(el) => setItem(el, targets.length)"
    class="ctx-item danger"
    type="button"
    role="menuitem"
    @click="emit('remove'); emit('close')"
  >
    <Trash2 :size="13" :stroke-width="1.5" non-scaling-stroke" />
    <span>删除任务</span>
  </button>
</div>
```

去掉容器上的 `tabindex="-1"`：菜单打开时焦点直接落在第一项，容器不需要可聚焦。

#### `Shift+F10` 唤出

在 `TaskRow.vue` 的 `.task-row` 上补一个 keydown。焦点在行内任意按钮上时事件会冒泡到这里：

```ts
/**
 * 键盘唤出菜单。Shift+F10 与菜单键是 Windows 的标准做法，
 * macOS 上通常不需要（右键菜单不是主要路径），但不做区分也不会有害。
 */
function onRowKeydown(event: KeyboardEvent) {
  // 正在编辑标题/标签时，F10 属于输入法或文本操作，不该抢
  if (editing.value !== null) return;
  const wantMenu = (event.key === "F10" && event.shiftKey) || event.key === "ContextMenu";
  if (!wantMenu) return;

  event.preventDefault();
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
  // 键盘唤出没有鼠标位置，落在行中心最符合预期
  emit("menu", props.task.id, rect.left + rect.width / 2, rect.top + rect.height / 2);
}
```

### 4.4 开关：不改

`AppearanceSettings.vue` 的两个 `toggle-row` 已经是 `<button role="switch" :aria-checked :disabled>`，键盘上 Space / Enter 天然可用，Reka 的 `SwitchRoot` 渲染出来完全一致。**换过去只是换个写法，零收益。**

唯一可补的是 `aria-labelledby`：现在标签文字在按钮内部，可读但不够明确。如果要更严格，给 `.toggle-name` 加 id、按钮上挂 `aria-labelledby`。属于可选优化。

### 4.5 Mod 键抽象

新建 `src/utils/shortcut.ts`：

```ts
/**
 * 快捷键文案的平台适配。
 *
 * 行为不用分叉——上层监听时已经同时接受 ctrlKey 与 metaKey；
 * 需要分叉的只有"显示成什么"，所以这里只管文案。
 */
const isMac = /mac/i.test(navigator.platform || navigator.userAgent);

/** `mod("Z")` → `⌘Z` / `Ctrl+Z`；`mod("Shift+Z")` → `⇧⌘Z` / `Ctrl+Shift+Z` */
export function mod(combo: string): string {
  if (!isMac) return `Ctrl+${combo}`;
  return combo.replace("Shift+", "⇧").replace("Alt+", "⌥").replace(/^/, "⌘");
}

export const IS_MAC = isMac;
```

`App.vue` 里 `title="撤销 (Ctrl+Z)"` 改为 `:label="\`撤销 \${mod('Z')}\`"`。

---

## 5. 样式规则（禁止项）

给后续加组件的人：

1. 不写死色值。颜色只从 `--bg` / `--surface` / `--text` / `--border` / `--accent*` / `--danger` / `--warn` / `--low` 取
2. 新增主题只改三处（`style.css` 的 `[data-theme]`、`preferences/theme.ts` 的 `THEMES`、`index.html` 白名单），不新增第四条路径
3. 不引入 Tailwind 或任何 UI 库的样式包。Reka 只提供行为，样式自己写
4. 浮层层级只用 `--z-*`，不写数字
5. 状态只叠加透明度，不新增状态色
6. 焦点用 `:focus-visible`，禁用 `:focus`
7. 动画只改 `transform` / `opacity`，时长 120~180ms，缓动 `ease-out`

---

## 6. 验收

### 键盘走查（逐个手测）

- 右键打开菜单 → 焦点在第一项 → `↓` 到末项再按 `↓` 回环到首项 → `↑` 反向
- `Home` / `End` 跳首尾
- `Esc` 关闭，焦点回到任务行；`Tab` 关闭菜单
- `Shift+F10` 在任务行上能唤出，位置在行中心
- 编辑标题时按 `Shift+F10` **不应**弹菜单
- tooltip：悬停 400ms 出现、快速划过不闪、Tab 聚焦图标按钮也出现
- 浮层被裁：任务行最右侧按钮的 tooltip 不被 `overflow: hidden` 切掉

### 命令

```bash
pnpm test
pnpm build                                  # 含 vue-tsc --noEmit，会检查 reka-ui 类型
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test
```

### 回归重点

- 主题切换 6 套 × 明暗 2 种下，tooltip 与菜单的背景、边框、阴影都不串色
- 开启 Mica 时浮层背景仍然是实色（`--surface` 派生自 `--surface-solid`，不受 `--window-alpha` 影响）——这条现有实现是对的，改造时别把它改坏

---

## 7. 分期与提交

| 阶段 | 内容 | 风险 |
| --- | --- | --- |
| 1 | 依赖 + `IconTip.vue` + `TooltipProvider` + tooltip 样式 | 低，纯增量 |
| 2 | 替换 `App.vue` / `TaskRow.vue` / `AppearanceSettings.vue` 的 `title` | 低，逐个替换逐个验 |
| 3 | `ContextMenu.vue` 键盘补齐 | 中，动的是已有逻辑 |
| 4 | token 补全（`--z-*` / `--shadow-*` / 字号间距） | 低，但要全局回归一遍 |
| 5 | `utils/shortcut.ts` + 平台分叉（窗口控件位置） | 低，Windows 上观感不变 |
| 6 | macOS 最小原生菜单 | 低，`#[cfg]` 隔离，Windows 构建不受影响 |

按项目约定提交，示例：

```
feat(ui): 图标按钮的 title 换成可样式的 tooltip

原生 title 延迟一到两秒且键盘聚焦时不显示，说明性文案读不到。
改用 Reka UI 的 Tooltip，并沿用现有 CSS 变量。
```

```
feat(ui): 右键菜单支持方向键与 Shift+F10

菜单此前只能鼠标操作，键盘用户无法到达「移动到」与「删除」。
```

```
refactor(ui): 浮层层级与阴影抽成 CSS 变量
```

阶段 1、2 可以先合并成一个提交，3 单独一个，4、5、6 各自独立。
