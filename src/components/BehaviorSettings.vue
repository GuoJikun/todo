<script setup lang="ts">
import {
  autostartState,
  behavior,
  setAutostart,
  setCloseToTray,
  setStartMinimized,
} from "../preferences/behavior";

/**
 * 关闭窗口的两种选择用分段控件而不是开关。
 *
 * 开关只能表达「是 / 否」，而这里问的是「哪一种」，标题写成「关闭时退出程序」
 * 反而要人先在脑子里做一次取反。
 */
const CLOSE_OPTIONS = [
  { value: true, label: "最小化到托盘" },
  { value: false, label: "退出程序" },
] as const;
</script>

<template>
  <div class="settings-card">
    <!-- 开发模式下禁用：注册表里写的是 target/debug 的 exe，装不下这种东西 -->
    <button
      class="toggle-row"
      type="button"
      role="switch"
      :aria-checked="behavior.autostart"
      :disabled="!autostartState.available"
      :title="
        autostartState.available
          ? '登录 Windows 后自动启动，启动时不弹窗口'
          : '开发模式不写注册表，打包后才可用'
      "
      @click="setAutostart(!behavior.autostart)"
    >
      <span class="toggle-name">
        开机自启
        <em v-if="!autostartState.available">打包后才可用</em>
        <em v-else-if="autostartState.error" class="setting-error">
          {{ autostartState.error }}
        </em>
        <em v-else>登录后自动启动，静默进托盘</em>
      </span>
      <span class="switch" :class="{ on: behavior.autostart }" aria-hidden="true" />
    </button>

    <div class="setting-field">
      <span class="setting-label">关闭窗口时</span>
      <div class="mode-seg">
        <button
          v-for="option in CLOSE_OPTIONS"
          :key="option.label"
          class="mode-btn"
          :class="{ active: behavior.closeToTray === option.value }"
          type="button"
          :aria-pressed="behavior.closeToTray === option.value"
          @click="setCloseToTray(option.value)"
        >
          <span>{{ option.label }}</span>
        </button>
      </div>
    </div>

    <button
      class="toggle-row"
      type="button"
      role="switch"
      :aria-checked="behavior.startMinimized"
      title="只影响手动启动；开机自启那一趟一律静默，不会弹窗"
      @click="setStartMinimized(!behavior.startMinimized)"
    >
      <span class="toggle-name">
        启动时最小化
        <em>直接进托盘，不占桌面</em>
      </span>
      <span class="switch" :class="{ on: behavior.startMinimized }" aria-hidden="true" />
    </button>
  </div>
</template>
