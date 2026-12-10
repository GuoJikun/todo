<script setup lang="ts">
import { ArrowLeft } from "@lucide/vue";

import AppearanceSettings from "./AppearanceSettings.vue";
import BehaviorSettings from "./BehaviorSettings.vue";
import UpdateSettings from "./UpdateSettings.vue";

// 只发一个「返回」，页面本身不关心主界面怎么切换；
// 关掉之后要不要恢复输入框焦点由 App 决定。
const emit = defineEmits<{ close: [] }>();
</script>

<template>
  <section class="settings" aria-label="设置">
    <header class="settings-head">
      <button
        class="settings-back"
        type="button"
        aria-label="返回任务列表"
        title="返回 (Esc)"
        @click="emit('close')"
      >
        <ArrowLeft :size="16" :stroke-width="1.5" non-scaling-stroke />
      </button>
      <h1 class="settings-title">设置</h1>
    </header>

    <div class="settings-body">
      <div class="settings-inner">
        <section class="settings-section">
          <h2>外观</h2>
          <AppearanceSettings />
        </section>

        <section class="settings-section">
          <h2>行为</h2>
          <BehaviorSettings />
        </section>

        <section class="settings-section">
          <h2>更新</h2>
          <UpdateSettings />
        </section>
      </div>
    </div>
  </section>
</template>
