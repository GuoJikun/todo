<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import { Hash, Inbox, Trash2 } from "@lucide/vue";

import { DEFAULT_LIST_ID } from "../constants";
import type { TaskList } from "../types";

/**
 * 任务行的右键菜单。
 *
 * 没有用下拉浮层挂在行内：行尾已经有 8 个控件，再塞一个会更挤；而 webview
 * 自带的右键菜单已经关掉了，这块地方正好空着。菜单只做「移动到别的列表」
 * 和「删除」两件事——能右键的东西越少，误点越少。
 */
const props = defineProps<{
  x: number;
  y: number;
  lists: TaskList[];
  /** 任务当前所在列表：已经在的列表不再列出来 */
  currentListId: number;
}>();

const emit = defineEmits<{
  "move-to": [listId: number];
  remove: [];
  close: [];
}>();

const box = ref<HTMLElement | null>(null);
const pos = ref({ left: props.x, top: props.y });

/** 默认清单始终是候选，再拼上用户列表，去掉任务当前所在的那个 */
const targets = computed(() =>
  [{ id: DEFAULT_LIST_ID, name: "默认清单", icon: Inbox }]
    .concat(props.lists.map((list) => ({ id: list.id, name: list.name, icon: Hash })))
    .filter((target) => target.id !== props.currentListId),
);

function close() {
  emit("close");
}

/** 菜单是 fixed 定位，页面一滚就和目标行错位了，直接关掉 */
function onViewportChange() {
  close();
}

function onKeyDown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    close();
  }
}

onMounted(async () => {
  await nextTick();

  // 贴边右键时菜单会超出窗口，翻到鼠标左/上方
  const el = box.value;
  if (el) {
    const rect = el.getBoundingClientRect();
    const margin = 8;
    pos.value = {
      left: Math.max(margin, Math.min(props.x, window.innerWidth - rect.width - margin)),
      top: Math.max(margin, Math.min(props.y, window.innerHeight - rect.height - margin)),
    };
    el.focus();
  }

  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("resize", onViewportChange);
  window.addEventListener("wheel", onViewportChange, { passive: true });
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeyDown, true);
  window.removeEventListener("resize", onViewportChange);
  window.removeEventListener("wheel", onViewportChange);
});
</script>

<template>
  <!-- 透明遮罩吃掉「点空白处」的那一下。没有它，关闭菜单的点击会穿透到
       下面的任务行，顺手把任务勾成完成，或者点到删除按钮。 -->
  <div class="ctx-backdrop" @pointerdown="close" @contextmenu.prevent="close" />

  <div
    ref="box"
    class="ctx-menu"
    role="menu"
    tabindex="-1"
    :style="{ left: `${pos.left}px`, top: `${pos.top}px` }"
    @contextmenu.prevent
  >
    <p class="ctx-label">移动到</p>

    <button
      v-for="target in targets"
      :key="target.id"
      class="ctx-item"
      type="button"
      role="menuitem"
      @click="emit('move-to', target.id); emit('close')"
    >
      <component :is="target.icon" :size="13" :stroke-width="1.5" non-scaling-stroke />
      <span>{{ target.name }}</span>
    </button>

    <div class="ctx-sep" />

    <button
      class="ctx-item danger"
      type="button"
      role="menuitem"
      @click="emit('remove'); emit('close')"
    >
      <Trash2 :size="13" :stroke-width="1.5" non-scaling-stroke />
      <span>删除任务</span>
    </button>
  </div>
</template>
