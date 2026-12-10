<script setup lang="ts">
import { Search, X } from "@lucide/vue";
import { ToggleGroupItem, ToggleGroupRoot } from "reka-ui";

import type { Counts, Filter } from "../types";

const props = defineProps<{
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
  { key: "active", label: "进行中" },
  { key: "done", label: "已完成" },
];

/**
 * 分段控件允许「再点一次取消」，但筛选必须始终有一个范围，
 * 所以空值挡掉。标签筛选相反：再点一次取消正是想要的行为。
 */
function pickFilter(value: unknown) {
  if (typeof value === "string") emit("change", value as Filter);
}

function pickTag(value: unknown) {
  // 取消选中时把当前标签再点一次，让上层的 toggle 语义把条件清掉
  if (typeof value === "string") emit("filter-tag", value);
  else if (props.activeTag) emit("filter-tag", props.activeTag);
}
</script>

<template>
  <div class="filter-area">
    <div class="filters">
      <ToggleGroupRoot
        class="filter-group"
        type="single"
        :model-value="filter"
        aria-label="筛选范围"
        @update:model-value="pickFilter"
      >
        <ToggleGroupItem
          v-for="item in items"
          :key="item.key"
          class="filter"
          :value="item.key"
        >
          {{ item.label }}
          <b>{{ counts[item.key] }}</b>
        </ToggleGroupItem>
      </ToggleGroupRoot>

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
    <ToggleGroupRoot
      v-if="tags.length > 0 || activeTag"
      class="tag-filter"
      type="single"
      :model-value="activeTag ?? undefined"
      aria-label="按标签筛选"
      @update:model-value="pickTag"
    >
      <ToggleGroupItem
        v-for="tag in tags"
        :key="tag"
        class="tag-chip"
        :value="tag"
      >
        {{ tag }}
      </ToggleGroupItem>
    </ToggleGroupRoot>
  </div>
</template>
