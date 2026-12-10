<script setup lang="ts">
import { openUpdateDialog } from "../update";

// 构建时由 vite.config.ts 从 package.json 注入，和标题栏显示的是同一个数
const currentVersion = __APP_VERSION__;
</script>

<template>
  <div class="settings-card">
    <div class="field">
      <div class="field-text">
        <div class="field-name">当前版本</div>
        <div class="field-note">
          v{{ currentVersion }} · 发现新版本会弹窗列出更新内容，可下载后直接安装并重启
        </div>
      </div>
      <div class="field-ctl">
        <button class="btn" type="button" @click="openUpdateDialog">检查更新</button>
      </div>
    </div>
  </div>
</template>
