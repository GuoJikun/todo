<script setup lang="ts">
import { Search, X } from "@lucide/vue";

import type { Counts, Filter } from "../types";

defineProps<{
  filter: Filter;
  counts: Counts;
  query: string;
  /** 当前列表下出现过的标签，用来做标签筛选 */
  tags: string[];
  activeTag: string | null;
}>();
const emit = defineEmits<{
  change: [filter: Filter];
  "update:query": [value: string];
  "filter-tag": [tag: string];
}>();

const items: { key: Filter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "active", label: "未完成" },
  { key: "done", label: "已完成" },
];
</script>

<template>
  <div class="filter-area">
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

    <!-- 标签排：只在真的有标签时出现。点一下只看这个标签，再点一下取消，
         这样标签既能当分类也能当导航，而不是只能挂在任务行上做装饰。 -->
    <div v-if="tags.length > 0 || activeTag" class="tag-filter">
      <button
        v-for="tag in tags"
        :key="tag"
        class="tag-chip"
        :class="{ active: activeTag?.toLowerCase() === tag.toLowerCase() }"
        type="button"
        :aria-pressed="activeTag?.toLowerCase() === tag.toLowerCase()"
        @click="emit('filter-tag', tag)"
      >
        {{ tag }}
      </button>
    </div>
  </div>
</template>
