<script setup lang="ts">
import { ref } from "vue";
import { Plus } from "@lucide/vue";

import { useImeGuard } from "../composables/useIme";

const props = defineProps<{ disabled?: boolean }>();
const emit = defineEmits<{ submit: [title: string] }>();

const draft = ref("");
const inputEl = ref<HTMLInputElement | null>(null);
const { onCompositionStart, onCompositionEnd, isImeEnter } = useImeGuard();

function submit() {
  const title = draft.value.trim();
  if (!title || props.disabled) return;

  emit("submit", title);
  draft.value = "";
  inputEl.value?.focus();
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    draft.value = "";
    return;
  }

  if (event.key !== "Enter") return;

  // 输入法选词时的回车不是提交，交给 useImeGuard 判断
  if (isImeEnter(event)) return;

  event.preventDefault();
  submit();
}

defineExpose({ focus: () => inputEl.value?.focus() });
</script>

<template>
  <div class="input-row">
    <input
      ref="inputEl"
      v-model="draft"
      class="task-input"
      type="text"
      placeholder="添加一个任务，回车确认"
      maxlength="200"
      autocomplete="off"
      spellcheck="false"
      :disabled="disabled"
      @keydown="onKeydown"
      @compositionstart="onCompositionStart"
      @compositionend="onCompositionEnd"
    />
    <button
      class="btn-primary"
      type="button"
      :disabled="disabled || draft.trim().length === 0"
      @click="submit"
    >
      <Plus :size="15" :stroke-width="2" non-scaling-stroke />
      <span>添加</span>
    </button>
  </div>
</template>
