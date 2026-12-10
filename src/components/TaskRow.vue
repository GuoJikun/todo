<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { CalendarDays, Check, Clock, GripVertical, Tag, X } from "@lucide/vue";

import { useImeGuard } from "../composables/useIme";
import { DUE_REMINDER_MINUTE, type Priority, type Repeat, type Task } from "../types";

const props = defineProps<{ task: Task; highlight?: boolean }>();
const emit = defineEmits<{
  toggle: [id: string];
  remove: [id: string];
  rename: [id: string, title: string];
  "set-priority": [id: string, priority: Priority];
  "set-tags": [id: string, tags: string[]];
  "set-due": [id: string, dueAt: number | null];
  "set-remind": [id: string, at: number | null, repeat: Repeat];
  "filter-tag": [tag: string];
  menu: [id: string, x: number, y: number];
  "drag-start": [id: string];
  "drag-over": [id: string];
  "drop-on": [fromId: string, toId: string];
  "drag-end": [];
}>();

const { onCompositionStart, onCompositionEnd, isImeEnter } = useImeGuard();

const editing = ref<null | "title" | "tags" | "due" | "remind">(null);
const titleDraft = ref("");
const tagDraft = ref("");
/** 提醒编辑期间「每天 / 一次」的草稿值，和输入框一起提交 */
const repeatDraft = ref<Repeat>("once");
/** 提醒输入框被真正改过没有。没改就关掉不该凭空造出一条提醒 */
const remindDirty = ref(false);
/** 打开提醒编辑时输入框显示的值 */
const remindDraft = ref("");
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

const startOfToday = () => {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return d.getTime();
};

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

/** 兜底提醒的时刻文案，跟 Rust 侧的常量对齐，改一处就够 */
const dueReminderTime = `${Math.floor(DUE_REMINDER_MINUTE / 60)}:${pad(
  DUE_REMINDER_MINUTE % 60,
)}`;

/** 只设了截止日期时，Rust 会在当天这个时刻兜底提醒一次。界面上要说清楚 */
const dueHint = computed(() =>
  props.task.dueAt === null
    ? `设置截止日期，当天 ${dueReminderTime} 会提醒一次`
    : `截止 ${dueLabel.value}，当天 ${dueReminderTime} 会提醒一次，点击修改`,
);

// ------------------------------------------------------------------ 提醒

/** Unix 秒 → input[type=datetime-local] 需要的 yyyy-mm-ddThh:mm（本地时区） */
function toDateTimeValue(ts: number): string {
  const d = new Date(ts * 1000);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(
    d.getHours(),
  )}:${pad(d.getMinutes())}`;
}

/** 没设过提醒时的默认值：下一个整点，免得用户每次都要拨半天 */
const defaultRemindValue = () => {
  const d = new Date();
  d.setMinutes(0, 0, 0);
  d.setHours(d.getHours() + 1);
  return toDateTimeValue(Math.floor(d.getTime() / 1000));
};

const remindLabel = computed(() => {
  const ts = props.task.remindAt;
  if (ts === null) return "";

  const d = new Date(ts * 1000);
  const hhmm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (props.task.repeat === "daily") return `每天 ${hhmm}`;

  const day = new Date(ts * 1000);
  day.setHours(0, 0, 0, 0);
  const diffDays = Math.round((day.getTime() - startOfToday()) / 86_400_000);

  if (diffDays === 0) return `今天 ${hhmm}`;
  if (diffDays === 1) return `明天 ${hhmm}`;
  if (diffDays === -1) return `昨天 ${hhmm}`;
  return `${d.getMonth() + 1}/${d.getDate()} ${hhmm}`;
});

function beginRemind() {
  repeatDraft.value = props.task.repeat;
  remindDraft.value =
    props.task.remindAt === null
      ? defaultRemindValue()
      : toDateTimeValue(props.task.remindAt);
  remindDirty.value = false;
  void open("remind");
}

function commitRemind(value: string) {
  if (editing.value !== "remind") return;
  editing.value = null;

  // 只是点开看了看就离开：保持原样。否则每次误碰都在给任务加提醒。
  if (!remindDirty.value) return;

  if (!value) {
    emit("set-remind", props.task.id, null, "once");
    return;
  }

  // datetime-local 不带时区，new Date 按本地时区解析，正是我们要的
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return;
  emit(
    "set-remind",
    props.task.id,
    Math.floor(parsed.getTime() / 1000),
    repeatDraft.value,
  );
}

/**
 * 「每天 / 一次」就地切换。
 *
 * 必须挡掉 mousedown 的默认行为：否则按钮抢走焦点，输入框先 blur 提交并
 * 关闭编辑区，这次点击根本落不到按钮上。
 */
function toggleRepeatDraft() {
  repeatDraft.value = repeatDraft.value === "daily" ? "once" : "daily";
  // 只改重复方式也是一次真实的修改，否则这次点击会被「没改过」挡掉
  remindDirty.value = true;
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

// ------------------------------------------------------------------ 右键菜单

function onContextMenu(event: MouseEvent) {
  emit("menu", props.task.id, event.clientX, event.clientY);
}

// ------------------------------------------------------------------ 拖拽

function onDragStart(event: DragEvent) {
  dragging.value = true;
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", props.task.id);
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
  if (!raw) return;
  emit("drop-on", raw, props.task.id);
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
    @contextmenu.prevent="onContextMenu"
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
      <span v-else class="title" title="双击修改，右键更多操作" @dblclick="beginTitle">
        {{ props.task.title }}
      </span>

      <div v-if="props.task.tags.length > 0 || editing === 'tags'" class="tags">
        <!-- 点标签名是筛选，点右边的叉才是移除。原先整颗都用来删除，
             结果标签只能当装饰，没法拿来当导航。 -->
        <span v-for="tag in props.task.tags" :key="tag" class="tag">
          <button
            class="tag-name"
            type="button"
            :title="`只看 ${tag}`"
            @click="emit('filter-tag', tag)"
          >
            {{ tag }}
          </button>
          <button
            class="tag-x"
            type="button"
            :aria-label="`移除标签 ${tag}`"
            @click="removeTag(tag)"
          >
            <X :size="9" :stroke-width="2" non-scaling-stroke />
          </button>
        </span>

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
      :title="dueHint"
      :aria-label="props.task.dueAt === null ? '设置截止日期' : `截止 ${dueLabel}，点击修改`"
      @click="open('due')"
    >
      <span v-if="props.task.dueAt !== null">{{ dueLabel }}</span>
      <CalendarDays v-else :size="13" :stroke-width="1.5" non-scaling-stroke />
    </button>

    <div v-if="editing === 'remind'" class="remind-edit">
      <input
        ref="fieldEl"
        class="date-input wide"
        type="datetime-local"
        :value="remindDraft"
        @input="remindDirty = true"
        @change="commitRemind(($event.target as HTMLInputElement).value)"
        @blur="commitRemind(($event.target as HTMLInputElement).value)"
        @keydown.esc="editing = null"
      />
      <!-- mousedown 必须 prevent：否则输入框先 blur 提交，按钮的 click 落空 -->
      <button
        class="repeat-btn"
        :class="{ on: repeatDraft === 'daily' }"
        type="button"
        :aria-pressed="repeatDraft === 'daily'"
        :title="repeatDraft === 'daily' ? '每天这个时刻提醒' : '只提醒这一次'"
        @mousedown.prevent
        @click="toggleRepeatDraft"
      >
        {{ repeatDraft === "daily" ? "每天" : "一次" }}
      </button>
    </div>
    <button
      v-else
      class="chip-btn time"
      :class="{ set: props.task.remindAt !== null }"
      type="button"
      :title="
        props.task.remindAt === null
          ? '设置提醒时刻'
          : `${remindLabel}，点击修改`
      "
      :aria-label="
        props.task.remindAt === null ? '设置提醒时刻' : `${remindLabel}提醒，点击修改`
      "
      @click="beginRemind"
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
