<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  Copy as RestoreIcon,
  Minus,
  Redo2,
  Square,
  Undo2,
  X,
} from "@lucide/vue";
import { TooltipProvider } from "reka-ui";

import FilterBar from "./components/FilterBar.vue";
import SettingsPage from "./components/SettingsPage.vue";
import Sidebar from "./components/Sidebar.vue";
import TaskInput from "./components/TaskInput.vue";
import TaskRow from "./components/TaskRow.vue";
import UpdateDialog from "./components/UpdateDialog.vue";
import { isTauriRuntime } from "./api/ipc";
import { ALL_LISTS_ID, DEFAULT_LIST_ID, TODAY_VIEW_ID } from "./constants";
import { useTodoStore } from "./stores/todo";
import { update } from "./update";

const store = useTodoStore();
const inputRef = ref<InstanceType<typeof TaskInput> | null>(null);

/**
 * 设置页接管整块内容区，而不是弹一个浮层。
 *
 * 设置项一多，浮层要么撑得比窗口还高，要么被迫内层滚动；整页切换则是
 * 原生滚动手感，以后加分组也不用改结构。切走期间主界面只是被 v-if 摘掉，
 * 状态在 store 里，回来原样还在。
 */
const settingsOpen = ref(false);

/** 关闭设置后把焦点还给输入框，「返回后可以直接接着记」比什么都不做顺手 */
function closeSettings() {
  settingsOpen.value = false;
  void inputRef.value?.focus();
}

// 构建时由 vite.config.ts 从 package.json 注入
const appVersion = __APP_VERSION__;

// 纯浏览器里调不到窗口 API，留个空壳让按钮变成无操作，而不是抛错
const appWindow = isTauriRuntime ? getCurrentWindow() : null;

const maximized = ref(false);
let unlistenResize: UnlistenFn | null = null;

const minimize = () => void appWindow?.minimize();
const toggleMaximize = () => void appWindow?.toggleMaximize();
// 关闭 = 收到托盘（Rust 侧拦截了 CloseRequested），不是退出应用
const closeWindow = () => void appWindow?.close();

/** 各列表的未完成数量，侧边栏用 */
const pendingByList = computed(() => {
  const map: Record<number, number> = {
    [ALL_LISTS_ID]: 0,
    [TODAY_VIEW_ID]: store.todayPending,
    [DEFAULT_LIST_ID]: 0,
  };
  for (const list of store.lists) map[list.id] = 0;

  for (const task of store.tasks) {
    if (task.done) continue;
    map[ALL_LISTS_ID] += 1;
    map[task.listId] = (map[task.listId] ?? 0) + 1;
  }
  return map;
});

// ------------------------------------------------------------------ 拖拽排序

const dragFrom = ref<string | null>(null);
const dropTarget = ref<string | null>(null);

function onDragStart(id: string) {
  dragFrom.value = id;
  dropTarget.value = null;
}

function onDragOver(id: string) {
  if (dragFrom.value === null || dragFrom.value === id) return;
  dropTarget.value = id;
}

function onDrop(fromId: string, toId: string) {
  store.moveTask(fromId, toId);
  dragFrom.value = null;
  dropTarget.value = null;
}

function onDragEnd() {
  dragFrom.value = null;
  dropTarget.value = null;
}

// 拖到侧边栏的某个列表上：整行的目标是「换列表」，不是排序
function onDropToList(listId: number) {
  if (dragFrom.value !== null) store.moveToList(dragFrom.value, listId);
  onDragEnd();
}

// ------------------------------------------------------------------ 清除已完成

/**
 * 两步确认，不弹模态框。
 *
 * 这个动作可撤销，代价只有一步 Ctrl+Z，不值得为它拦一个弹窗；但误点一次
 * 清掉一整屏也够难受的，所以第一次点击只把按钮变成「确认清除 N 条？」。
 */
const clearArmed = ref(false);
let clearTimer: number | undefined;

function disarmClear() {
  clearArmed.value = false;
  if (clearTimer !== undefined) {
    window.clearTimeout(clearTimer);
    clearTimer = undefined;
  }
}

function onClearCompleted() {
  if (!clearArmed.value) {
    clearArmed.value = true;
    clearTimer = window.setTimeout(disarmClear, 4000);
    return;
  }

  disarmClear();
  store.clearCompleted();
}

// 范围切走了、或者已经没有已完成的，确认状态就该作废
watch([() => store.activeListId, () => store.counts.done], () => disarmClear());

// ------------------------------------------------------------------ 快捷键

/**
 * 撤销 / 重做。输入框里的 Ctrl+Z 属于文本框自己的编辑历史，
 * 不能抢过来做全局撤销，否则用户在标题里打错字想撤回，结果把整条任务撤没了。
 */
function onGlobalKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && settingsOpen.value) {
    event.preventDefault();
    closeSettings();
    return;
  }

  const target = event.target as HTMLElement | null;
  const inField =
    target !== null &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.isContentEditable);
  if (inField) return;

  if (!event.ctrlKey && !event.metaKey) return;

  const key = event.key.toLowerCase();
  if (key === "z") {
    event.preventDefault();
    if (event.shiftKey) store.redo();
    else store.undo();
  } else if (key === "y") {
    event.preventDefault();
    store.redo();
  }
}

// 应用常驻托盘，可能跨过午夜都不重启：「今天」的日期边界要自己跟上。
// 半分钟对一次（动作内部无变化即返回）；窗口重新获得焦点时也补一次。
const syncDay = () => store.refreshDay();
let dayTimer: number | undefined;

onMounted(async () => {
  window.addEventListener("keydown", onGlobalKeydown);
  window.addEventListener("focus", syncDay);
  document.addEventListener("visibilitychange", syncDay);
  dayTimer = window.setInterval(syncDay, 30_000);

  await store.load();
  inputRef.value?.focus();

  if (!appWindow) return;

  // 最大化 / 还原要让图标跟着变，否则同一个方块图标点完不知所踪
  maximized.value = await appWindow.isMaximized();
  unlistenResize = await appWindow.onResized(async () => {
    if (!appWindow) return;
    maximized.value = await appWindow.isMaximized();
  });
});

onUnmounted(() => {
  window.removeEventListener("keydown", onGlobalKeydown);
  window.removeEventListener("focus", syncDay);
  document.removeEventListener("visibilitychange", syncDay);
  if (dayTimer !== undefined) window.clearInterval(dayTimer);
  unlistenResize?.();
});

// ------------------------------------------------------------------ 文案

const emptyHint = computed(() => {
  if (store.query.trim()) return `没有匹配「${store.query.trim()}」的任务`;
  if (store.activeTag) return `没有带「${store.activeTag}」标签的任务`;
  if (store.filter === "active") return "这个范围内的任务都做完了";
  if (store.filter === "done") return "还没有完成的任务";
  if (store.activeListId === TODAY_VIEW_ID) return "今天没有要处理的任务";
  if (store.activeListId !== ALL_LISTS_ID) return "这个列表还没有任务";
  return "还没有任务，在上面输入一条开始";
});

/**
 * 保存状态常挂在状态栏右侧，不闪一下就消失：用户随时能确认数据在盘上。
 * 出错优先于提示，提示优先于保存态——三件事同时发生时报最要紧的那件。
 */
const statusText = computed(() => {
  if (store.error) return store.error;
  if (store.notice) return store.notice;
  if (store.saving) return "保存中…";
  return "已保存";
});

const statusKind = computed(() => {
  if (store.error) return "error";
  if (store.notice) return "warn";
  return "";
});
</script>

<template>
  <!-- 悬浮提示的延迟在全站统一，所以 Provider 放在最外面：
      挨个 Tooltip 设 delay 迟早会漏掉一个 -->
  <TooltipProvider :delay-duration="400">
    <div class="root">
    <header class="titlebar" data-tauri-drag-region="deep">
      <div class="titlebar-title">
        <span class="app-name">Todo</span>
        <span class="app-version">v{{ appVersion }}</span>
      </div>

      <div class="titlebar-actions">
        <button class="win-btn" type="button" aria-label="最小化" @click="minimize">
          <Minus :size="15" :stroke-width="1.4" non-scaling-stroke />
        </button>
        <button
          class="win-btn"
          type="button"
          :aria-label="maximized ? '还原窗口' : '最大化窗口'"
          @click="toggleMaximize"
        >
          <RestoreIcon
            v-if="maximized"
            :size="13"
            :stroke-width="1.4"
            non-scaling-stroke
          />
          <Square v-else :size="12" :stroke-width="1.4" non-scaling-stroke />
        </button>
        <button
          class="win-btn close"
          type="button"
          aria-label="关闭窗口"
          @click="closeWindow"
        >
          <X :size="15" :stroke-width="1.4" non-scaling-stroke />
        </button>
      </div>
    </header>

    <div v-if="!settingsOpen" class="shell">
      <Sidebar
        :lists="store.lists"
        :active-id="store.activeListId"
        :pending="pendingByList"
        :dragging="dragFrom !== null"
        @select="store.setActiveList"
        @add="store.addList"
        @rename="store.renameList"
        @remove="store.removeList"
        @drop-task="onDropToList"
        @open-settings="settingsOpen = true"
      />

      <main class="app">
        <TaskInput ref="inputRef" :disabled="store.loading" @submit="store.add" />

        <FilterBar
          :filter="store.filter"
          :counts="store.counts"
          :query="store.query"
          :tags="store.allTags"
          :active-tag="store.activeTag"
          @change="store.setFilter"
          @update:query="store.setQuery"
          @filter-tag="store.toggleTag"
        />

        <section class="list">
          <TaskRow
            v-for="task in store.visible"
            :key="task.id"
            :task="task"
            :lists="store.lists"
            :highlight="dropTarget === task.id"
            @toggle="store.toggle"
            @rename="store.rename"
            @set-priority="store.setPriority"
            @set-tags="store.setTags"
            @set-due="store.setDue"
            @set-remind="store.setRemind"
            @filter-tag="store.toggleTag"
            @move-to="(listId) => store.moveToList(task.id, listId)"
            @remove="store.remove(task.id)"
            @drag-start="onDragStart"
            @drag-over="onDragOver"
            @drop-on="onDrop"
            @drag-end="onDragEnd"
          />
          <p v-if="store.visible.length === 0" class="empty">{{ emptyHint }}</p>
        </section>

        <footer class="status">
          <div class="status-left">
            <button
              class="icon-btn"
              type="button"
              aria-label="撤销"
              title="撤销 (Ctrl+Z)"
              :disabled="!store.canUndo"
              @click="store.undo()"
            >
              <Undo2 :size="13" :stroke-width="1.6" non-scaling-stroke />
            </button>
            <button
              class="icon-btn"
              type="button"
              aria-label="重做"
              title="重做 (Ctrl+Shift+Z)"
              :disabled="!store.canRedo"
              @click="store.redo()"
            >
              <Redo2 :size="13" :stroke-width="1.6" non-scaling-stroke />
            </button>
            <span>{{ store.counts.done }} / {{ store.counts.all }} 已完成</span>
            <button
              v-if="store.counts.done > 0"
              class="text-btn"
              :class="{ armed: clearArmed }"
              type="button"
              title="清除当前列表里已完成的任务，可用 Ctrl+Z 撤销"
              @click="onClearCompleted"
            >
              {{ clearArmed ? `确认清除 ${store.counts.done} 条？` : "清除已完成" }}
            </button>
          </div>
          <!-- 报错可能很长，状态栏放不下：挂 title 让鼠标能看全 -->
          <span class="status-saved" :class="statusKind" :title="statusText">
            <span class="dot" aria-hidden="true" />
            {{ statusText }}
          </span>
        </footer>
      </main>
    </div>
    <SettingsPage v-else @close="closeSettings" />

    <!-- 更新弹窗挂在根节点上：它是模态的，不该受内容区滚动与切换影响 -->
    <UpdateDialog v-if="update.open" />
    </div>
  </TooltipProvider>
</template>
