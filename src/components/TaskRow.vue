<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { CalendarDays, Check, Clock, GripVertical, Tag, X } from "@lucide/vue";

import { useImeGuard } from "../composables/useIme";
import type { Priority, Task } from "../types";

const props = defineProps<{ task: Task; highlight?: boolean }>();
const emit = defineEmits<{
  toggle: [id: number];
  remove: [id: number];
  rename: [id: number, title: string];
  "set-priority": [id: number, priority: Priority];
  "set-tags": [id: number, tags: string[]];
  "set-due": [id: number, dueAt: number | null];
  "set-remind": [id: number, minute: number | null];
  "drag-start": [id: number];
  "drag-over": [id: number];
  "drop-on": [fromId: number, toId: number];
  "drag-end": [];
}>();

const { onCompositionStart, onCompositionEnd, isImeEnter } = useImeGuard();

const editing = ref<null | "title" | "tags" | "due" | "remind">(null);
const titleDraft = ref("");
const tagDraft = ref("");
/** 同一时刻只会有一个输入框存在，共用一个 ref */
const fieldEl = ref<HTMLInputElement | null>(null);
const dragging = ref(false);

const pad = (n: number) => String(n).padStart(2, "0");

async function open(kind: "title" | "tags" | "due" | "remind") {
  editing.value = kind;
  await nextTick();

  const el = fieldEl.value;
  if (!el) return;
  el.focus();

  // 部分 WebView 版本不支持 showPicker，失败就算了，用户自己点
  if (kind === "due" || kind === "remind") {
    try {
      el.showPicker();
    } catch {
      /* 忽略：不让一个可选的便利功能打断流程 */
    }
  }
}

// ------------------------------------------------------------------ 标题

function beginTitle() {
  titleDraft.value = props.task.title;
  void open("title");
}

function commitTitle() {
  if (editing.value !== "title") return;
  const value = titleDraft.value.trim();
  editing.value = null;
  if (value && value !== props.task.title) emit("rename", props.task.id, value);
}

function onTitleKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    editing.value = null;
    return;
  }
  if (event.key !== "Enter" || isImeEnter(event)) return;
  event.preventDefault();
  commitTitle();
}

// ------------------------------------------------------------------ 标签

function beginTags() {
  tagDraft.value = props.task.tags.join(" ");
  void open("tags");
}

function commitTags() {
  if (editing.value !== "tags") return;
  const raw = tagDraft.value.trim();
  editing.value = null;

  // 空格、逗号都当分隔符，中文逗号一并认
  const tags = raw ? raw.split(/[\s,，、]+/).filter(Boolean) : [];
  emit("set-tags", props.task.id, tags);
}

function onTagKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    editing.value = null;
    return;
  }
  if (event.key !== "Enter" || isImeEnter(event)) return;
  event.preventDefault();
  commitTags();
}

function removeTag(tag: string) {
  emit(
    "set-tags",
    props.task.id,
    props.task.tags.filter((item) => item !== tag),
  );
}

// ------------------------------------------------------------------ 截止日期

/** Unix 秒 → input[type=date] 需要的 yyyy-mm-dd（本地时区） */
function toDateValue(ts: number): string {
  const d = new Date(ts * 1000);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function commitDue(value: string) {
  if (editing.value !== "due") return;
  editing.value = null;

  if (!value) {
    emit("set-due", props.task.id, null);
    return;
  }

  const parsed = new Date(`${value}T00:00:00`);
  if (Number.isNaN(parsed.getTime())) return;
  emit("set-due", props.task.id, Math.floor(parsed.getTime() / 1000));
}

const startOfToday = () => {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return d.getTime();
};

const dueLabel = computed(() => {
  const ts = props.task.dueAt;
  if (ts === null) return "";

  const d = new Date(ts * 1000);
  const diffDays = Math.round((d.getTime() - startOfToday()) / 86_400_000);

  if (diffDays === 0) return "今天";
  if (diffDays === 1) return "明天";
  if (diffDays === -1) return "昨天";
  return `${d.getMonth() + 1}/${d.getDate()}`;
});

const overdue = computed(() => {
  const ts = props.task.dueAt;
  if (ts === null || props.task.done) return false;
  return ts < startOfToday() / 1000;
});

// ------------------------------------------------------------------ 提醒

const remindLabel = computed(() => {
  const minute = props.task.remindAt;
  if (minute === null) return "";
  return `${pad(Math.floor(minute / 60))}:${pad(minute % 60)}`;
});

function commitRemind(value: string) {
  if (editing.value !== "remind") return;
  editing.value = null;

  if (!value) {
    emit("set-remind", props.task.id, null);
    return;
  }

  const [hours, minutes] = value.split(":").map(Number);
  if (Number.isNaN(hours) || Number.isNaN(minutes)) return;
  emit("set-remind", props.task.id, hours * 60 + minutes);
}

// ------------------------------------------------------------------ 优先级

const PRIORITY_CYCLE: Priority[] = ["normal", "high", "low"];
const PRIORITY_TEXT: Record<Priority, string> = { high: "高", normal: "普通", low: "低" };

function cyclePriority() {
  const index = PRIORITY_CYCLE.indexOf(props.task.priority);
  emit(
    "set-priority",
    props.task.id,
    PRIORITY_CYCLE[(index + 1) % PRIORITY_CYCLE.length],
  );
}

// ------------------------------------------------------------------ 拖拽

function onDragStart(event: DragEvent) {
  dragging.value = true;
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", String(props.task.id));
  }
  emit("drag-start", props.task.id);
}

function onDragOver(event: DragEvent) {
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  emit("drag-over", props.task.id);
}

function onDrop(event: DragEvent) {
  event.preventDefault();
  const raw = event.dataTransfer?.getData("text/plain");
  const fromId = Number(raw);
  if (raw && Number.isFinite(fromId)) emit("drop-on", fromId, props.task.id);
}

function onDragEnd() {
  dragging.value = false;
  emit("drag-end");
}
</script>

<template>
  <div
    class="task-row"
    :class="{ done: props.task.done, highlight: props.highlight, dragging }"
    @dragover="onDragOver"
    @drop="onDrop"
  >
    <button
      class="grip"
      type="button"
      draggable="true"
      aria-label="拖动排序"
      @dragstart="onDragStart"
      @dragend="onDragEnd"
    >
      <GripVertical :size="14" :stroke-width="1.4" non-scaling-stroke />
    </button>

    <button
      class="check"
      type="button"
      :aria-pressed="props.task.done"
      :aria-label="props.task.done ? '标记为未完成' : '标记为完成'"
      @click="emit('toggle', props.task.id)"
    >
      <Check v-if="props.task.done" :size="12" :stroke-width="2.8" non-scaling-stroke />
    </button>

    <button
      class="prio"
      :class="props.task.priority"
      type="button"
      :aria-label="`优先级：${PRIORITY_TEXT[props.task.priority]}，点击切换`"
      @click="cyclePriority"
    >
      <span class="prio-dot" />
    </button>

    <div class="body">
      <input
        v-if="editing === 'title'"
        ref="fieldEl"
        v-model="titleDraft"
        class="title-input"
        type="text"
        maxlength="200"
        @keydown="onTitleKeydown"
        @blur="commitTitle"
        @compositionstart="onCompositionStart"
        @compositionend="onCompositionEnd"
      />
      <span v-else class="title" title="双击修改" @dblclick="beginTitle">
        {{ props.task.title }}
      </span>

      <div v-if="props.task.tags.length > 0 || editing === 'tags'" class="tags">
        <button
          v-for="tag in props.task.tags"
          :key="tag"
          class="tag"
          type="button"
          :title="`移除标签 ${tag}`"
          @click="removeTag(tag)"
        >
          <span>{{ tag }}</span>
          <X :size="9" :stroke-width="2" non-scaling-stroke />
        </button>

        <input
          v-if="editing === 'tags'"
          ref="fieldEl"
          v-model="tagDraft"
          class="tag-input"
          type="text"
          placeholder="标签，用空格分隔"
          maxlength="120"
          autocomplete="off"
          @keydown="onTagKeydown"
          @blur="commitTags"
          @compositionstart="onCompositionStart"
          @compositionend="onCompositionEnd"
        />
      </div>
    </div>

    <input
      v-if="editing === 'due'"
      ref="fieldEl"
      class="date-input"
      type="date"
      :value="props.task.dueAt === null ? '' : toDateValue(props.task.dueAt)"
      @change="commitDue(($event.target as HTMLInputElement).value)"
      @blur="commitDue(($event.target as HTMLInputElement).value)"
      @keydown.esc="editing = null"
    />
    <button
      v-else
      class="chip-btn due"
      :class="{ set: props.task.dueAt !== null, overdue }"
      type="button"
      :aria-label="props.task.dueAt === null ? '设置截止日期' : `截止 ${dueLabel}，点击修改`"
      @click="open('due')"
    >
      <span v-if="props.task.dueAt !== null">{{ dueLabel }}</span>
      <CalendarDays v-else :size="13" :stroke-width="1.5" non-scaling-stroke />
    </button>

    <input
      v-if="editing === 'remind'"
      ref="fieldEl"
      class="date-input"
      type="time"
      step="60"
      :value="props.task.remindAt === null ? '' : remindLabel"
      @change="commitRemind(($event.target as HTMLInputElement).value)"
      @blur="commitRemind(($event.target as HTMLInputElement).value)"
      @keydown.esc="editing = null"
    />
    <button
      v-else
      class="chip-btn time"
      :class="{ set: props.task.remindAt !== null }"
      type="button"
      :aria-label="
        props.task.remindAt === null
          ? '设置每日提醒时间'
          : `每日 ${remindLabel} 提醒，点击修改`
      "
      @click="open('remind')"
    >
      <span v-if="props.task.remindAt !== null">{{ remindLabel }}</span>
      <Clock v-else :size="13" :stroke-width="1.5" non-scaling-stroke />
    </button>

    <button
      class="icon-btn"
      type="button"
      aria-label="编辑标签"
      @click="beginTags"
    >
      <Tag :size="13" :stroke-width="1.5" non-scaling-stroke />
    </button>

    <button
      class="remove"
      type="button"
      aria-label="删除任务"
      @click="emit('remove', props.task.id)"
    >
      <X :size="14" :stroke-width="1.8" non-scaling-stroke />
    </button>
  </div>
</template>
