<script setup lang="ts">
import { openUpdateDialog } from "../update";

// 构建时由 vite.config.ts 从 package.json 注入，和标题栏显示的是同一个数
const currentVersion = __APP_VERSION__;
</script>

<template>
  <div class="settings-card">
    <div class="setting-row">
      <div class="setting-text">
        <span class="setting-name">当前版本</span>
        <span class="setting-desc">v{{ currentVersion }}</span>
      </div>
      <button class="btn" type="button" @click="openUpdateDialog">检查更新</button>
    </div>

    <p class="setting-hint">
      发现新版本会弹窗列出更新内容，可以下载后直接安装并重启。
    </p>
  </div>
</template>
