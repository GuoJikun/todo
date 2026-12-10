<script setup lang="ts">
import { SwitchRoot, SwitchThumb, ToggleGroupItem, ToggleGroupRoot } from "reka-ui";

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
  { value: "tray", label: "最小化到托盘" },
  { value: "quit", label: "退出程序" },
] as const;

/** 分段控件的值是字符串，转回 true / false 才写进偏好 */
function pickClose(value: unknown) {
  if (value === "tray") setCloseToTray(true);
  else if (value === "quit") setCloseToTray(false);
}
</script>

<template>
  <div class="settings-card">
    <!-- 开发模式下禁用：注册表里写的是 target/debug 的 exe，装不下这种东西 -->
    <div class="field">
      <div class="field-text">
        <div class="field-name">开机自启</div>
        <div
          class="field-note"
          :class="{ error: autostartState.available && autostartState.error }"
        >
          <template v-if="!autostartState.available">打包后才可用</template>
          <template v-else-if="autostartState.error">
            {{ autostartState.error }}
          </template>
          <template v-else>登录后自动启动，静默进托盘</template>
        </div>
      </div>
      <div class="field-ctl">
        <SwitchRoot
          class="switch"
          :model-value="behavior.autostart"
          :disabled="!autostartState.available"
          aria-label="开机自启"
          @update:model-value="setAutostart($event)"
        >
          <SwitchThumb class="switch-thumb" />
        </SwitchRoot>
      </div>
    </div>

    <div class="field">
      <div class="field-text">
        <div class="field-name">关闭窗口时</div>
        <div class="field-note">定时提醒依赖进程常驻</div>
      </div>
      <div class="field-ctl">
        <ToggleGroupRoot
          class="mode-seg"
          type="single"
          :model-value="behavior.closeToTray ? 'tray' : 'quit'"
          aria-label="关闭窗口时"
          @update:model-value="pickClose"
        >
          <ToggleGroupItem
            v-for="option in CLOSE_OPTIONS"
            :key="option.value"
            class="mode-btn"
            :value="option.value"
          >
            <span>{{ option.label }}</span>
          </ToggleGroupItem>
        </ToggleGroupRoot>
      </div>
    </div>

    <div class="field">
      <div class="field-text">
        <div class="field-name">启动时最小化</div>
        <div class="field-note">只影响手动启动，不占桌面</div>
      </div>
      <div class="field-ctl">
        <SwitchRoot
          class="switch"
          :model-value="behavior.startMinimized"
          aria-label="启动时最小化"
          @update:model-value="setStartMinimized($event)"
        >
          <SwitchThumb class="switch-thumb" />
        </SwitchRoot>
      </div>
    </div>
  </div>
</template>
