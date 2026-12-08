<script setup lang="ts">
import { Search, X } from "@lucide/vue";

import type { Counts, Filter } from "../types";

defineProps<{ filter: Filter; counts: Counts; query: string }>();
const emit = defineEmits<{
  change: [filter: Filter];
  "update:query": [value: string];
}>();

const items: { key: Filter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "active", label: "未完成" },
  { key: "done", label: "已完成" },
];
</script>

<template>
  <div class="filter-bar">
    <div class="chips">
      <button
        v-for="item in items"
        :key="item.key"
        class="chip"
        :class="{ active: filter === item.key }"
        type="button"
        @click="emit('change', item.key)"
      >
        {{ item.label }} {{ counts[item.key] }}
      </button>
    </div>

    <label class="search">
      <Search :size="13" :stroke-width="1.6" non-scaling-stroke />
      <input
        class="search-input"
        type="text"
        placeholder="搜索标题或标签"
        maxlength="80"
        autocomplete="off"
        spellcheck="false"
        :value="query"
        @input="emit('update:query', ($event.target as HTMLInputElement).value)"
        @keydown.esc="emit('update:query', '')"
      />
      <button
        v-if="query"
        class="search-clear"
        type="button"
        aria-label="清除搜索"
        @click="emit('update:query', '')"
      >
        <X :size="12" :stroke-width="2" non-scaling-stroke />
      </button>
    </label>
  </div>
</template>
