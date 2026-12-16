<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { CalendarDays, Hash, Inbox, Layers, Plus, Settings, X } from "@lucide/vue";

import { useImeGuard } from "../composables/useIme";
import { ALL_LISTS_ID, DEFAULT_LIST_ID, TODAY_VIEW_ID } from "../constants";
import type { TaskList } from "../types";

const props = defineProps<{
  lists: TaskList[];
  activeId: number;
  /** 各列表的未完成数量，键是列表 id */
  pending: Record<number, number>;
  /** 是否正在拖动任务。不拖的时候不该有任何落点高亮 */
  dragging: boolean;
}>();

const emit = defineEmits<{
  select: [id: number];
  add: [name: string];
  rename: [id: number, name: string];
  remove: [id: number];
  "drop-task": [listId: number];
  /** 设置入口收在侧栏底部：标题栏右侧留给窗口控件，那是系统预期的位置 */
  "open-settings": [];
}>();

/** 拖到侧边栏上时高亮的列表 id */
const overId = ref<number | null>(null);

function onDragOver(listId: number, event: DragEvent) {
  if (!props.dragging) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  overId.value = listId;
}

function onDropToList(listId: number, event: DragEvent) {
  event.preventDefault();
  overId.value = null;
  if (!props.dragging) return;
  emit("drop-task", listId);
}

// 拖拽结束时没有 drop（比如按了 Esc），高亮要自己退掉
watch(
  () => props.dragging,
  (active) => {
    if (!active) overId.value = null;
  },
);

const { onCompositionStart, onCompositionEnd, isImeEnter } = useImeGuard();

const adding = ref(false);
const newName = ref("");
const addEl = ref<HTMLInputElement | null>(null);

const renamingId = ref<number | null>(null);
const renameDraft = ref("");
const renameEl = ref<HTMLInputElement | null>(null);

/**
 * v-for 里的字符串 ref 会被 Vue 收集成数组，focus() 就无从下手了。
 * 用函数 ref 手动接收当前挂载的那个元素。
 */
function bindRenameEl(el: unknown) {
  renameEl.value = (el as HTMLInputElement | null) ?? null;
}

async function beginAdd() {
  adding.value = true;
  await nextTick();
  addEl.value?.focus();
}

function commitAdd() {
  if (!adding.value) return;
  const name = newName.value.trim();
  adding.value = false;
  newName.value = "";
  if (name) emit("add", name);
}

function onAddKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    adding.value = false;
    newName.value = "";
    return;
  }
  if (event.key !== "Enter" || isImeEnter(event)) return;
  event.preventDefault();
  commitAdd();
}

async function beginRename(list: TaskList) {
  // 默认列表是虚拟的，名字固定，不允许改
  if (list.id === DEFAULT_LIST_ID) return;

  renamingId.value = list.id;
  renameDraft.value = list.name;
  await nextTick();
  renameEl.value?.focus();
  renameEl.value?.select();
}

function commitRename() {
  if (renamingId.value === null) return;
  const id = renamingId.value;
  const name = renameDraft.value.trim();
  renamingId.value = null;
  if (name) emit("rename", id, name);
}

function onRenameKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    renamingId.value = null;
    return;
  }
  if (event.key !== "Enter" || isImeEnter(event)) return;
  event.preventDefault();
  commitRename();
}
</script>

<template>
  <nav class="sidebar">
    <div class="side-group">
      <div class="side-head">视图</div>

      <button
        class="side-item"
        :class="{ active: activeId === ALL_LISTS_ID }"
        type="button"
        @click="emit('select', ALL_LISTS_ID)"
      >
        <Layers :size="14" :stroke-width="1.5" non-scaling-stroke />
        <span class="side-name">全部任务</span>
        <em v-if="pending[ALL_LISTS_ID]">{{ pending[ALL_LISTS_ID] }}</em>
      </button>

      <button
        class="side-item"
        :class="{ active: activeId === TODAY_VIEW_ID }"
        type="button"
        title="今天要处理的任务：今天或逾期的截止日、今天的提醒与每日提醒"
        @click="emit('select', TODAY_VIEW_ID)"
      >
        <CalendarDays :size="14" :stroke-width="1.5" non-scaling-stroke />
        <span class="side-name">今天</span>
        <em v-if="pending[TODAY_VIEW_ID]">{{ pending[TODAY_VIEW_ID] }}</em>
      </button>
    </div>

    <!-- 新建入口收进组标题，悬停才出现：清单多了也不必滚到底找按钮 -->
    <div class="side-group">
      <div class="side-head">
        清单
        <button
          class="side-add"
          type="button"
          aria-label="新建列表"
          title="新建列表"
          @click="beginAdd"
        >
          <Plus :size="12" :stroke-width="2" non-scaling-stroke />
        </button>
      </div>

      <button
        class="side-item"
        :class="{
          active: activeId === DEFAULT_LIST_ID,
          'drop-into': overId === DEFAULT_LIST_ID,
        }"
        type="button"
        title="默认清单，可把任务拖到这里"
        @click="emit('select', DEFAULT_LIST_ID)"
        @dragover="onDragOver(DEFAULT_LIST_ID, $event)"
        @drop="onDropToList(DEFAULT_LIST_ID, $event)"
      >
        <Inbox :size="14" :stroke-width="1.5" non-scaling-stroke />
        <span class="side-name">默认清单</span>
        <em v-if="pending[DEFAULT_LIST_ID]">{{ pending[DEFAULT_LIST_ID] }}</em>
      </button>

      <div v-for="list in lists" :key="list.id" class="side-row">
        <button
          v-if="renamingId !== list.id"
          class="side-item"
          :class="{ active: activeId === list.id, 'drop-into': overId === list.id }"
          type="button"
          title="双击重命名，可把任务拖到这里"
          @click="emit('select', list.id)"
          @dblclick="beginRename(list)"
          @dragover="onDragOver(list.id, $event)"
          @drop="onDropToList(list.id, $event)"
        >
          <Hash :size="14" :stroke-width="1.5" non-scaling-stroke />
          <span class="side-name">{{ list.name }}</span>
          <em v-if="pending[list.id]">{{ pending[list.id] }}</em>
        </button>

        <input
          v-else
          :ref="bindRenameEl"
          v-model="renameDraft"
          class="side-input"
          type="text"
          maxlength="40"
          @keydown="onRenameKeydown"
          @blur="commitRename"
          @compositionstart="onCompositionStart"
          @compositionend="onCompositionEnd"
        />

        <!-- 重命名时藏掉删除按钮：它是绝对定位浮在输入框右端的，
             正压在正在编辑的文字上，点一下就把整个列表删了。 -->
        <button
          v-if="renamingId !== list.id"
          class="side-del"
          type="button"
          :aria-label="`删除列表 ${list.name}`"
          title="删除列表，任务会退回默认清单"
          @click="emit('remove', list.id)"
        >
          <X :size="12" :stroke-width="2" non-scaling-stroke />
        </button>
      </div>

      <input
        v-if="adding"
        ref="addEl"
        v-model="newName"
        class="side-input"
        type="text"
        placeholder="列表名，回车确认"
        maxlength="40"
        @keydown="onAddKeydown"
        @blur="commitAdd"
        @compositionstart="onCompositionStart"
        @compositionend="onCompositionEnd"
      />
    </div>

    <div class="side-foot">
      <button class="side-item" type="button" @click="emit('open-settings')">
        <Settings :size="14" :stroke-width="1.5" non-scaling-stroke />
        <span class="side-name">设置</span>
      </button>
    </div>
  </nav>
</template>
