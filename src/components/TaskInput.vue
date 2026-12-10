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
  <!-- 一个容器装下加号、输入框和回车提示：不再有独立按钮，
       也就没有「按钮什么时候可点」这个多余状态 -->
  <div class="composer">
    <Plus :size="15" :stroke-width="1.8" non-scaling-stroke />
    <input
      ref="inputEl"
      v-model="draft"
      type="text"
      placeholder="添加任务，回车确认"
      maxlength="200"
      autocomplete="off"
      spellcheck="false"
      :disabled="disabled"
      @keydown="onKeydown"
      @compositionstart="onCompositionStart"
      @compositionend="onCompositionEnd"
    />
    <kbd>Enter</kbd>
  </div>
</template>
