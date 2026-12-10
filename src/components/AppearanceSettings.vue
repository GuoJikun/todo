<script setup lang="ts">
import { Moon, Monitor, Sun } from "@lucide/vue";
import {
  RadioGroupItem,
  RadioGroupRoot,
  SwitchRoot,
  SwitchThumb,
  ToggleGroupItem,
  ToggleGroupRoot,
} from "reka-ui";

import {
  appearance,
  MODES,
  setMode,
  setTheme,
  swatchStyle,
  THEMES,
  type ModePref,
  type ThemeId,
} from "../preferences/theme";
import {
  materialState,
  toggleMaterial,
  toggleTranslucent,
} from "../preferences/material";

const ICONS = { light: Sun, dark: Moon, auto: Monitor } as const;

/**
 * 分段控件在单选模式下允许「再点一次取消」，但明暗没有「不选」这种状态，
 * 所以空值一律挡掉，保持原值不动。
 */
function pickMode(value: unknown) {
  if (typeof value === "string") setMode(value as ModePref);
}

function pickTheme(value: unknown) {
  if (typeof value === "string") setTheme(value as ThemeId);
}
</script>

<template>
  <div class="settings-card">
    <div class="field">
      <div class="field-text">
        <div class="field-name">明暗</div>
      </div>
      <div class="field-ctl">
        <ToggleGroupRoot
          class="mode-seg"
          type="single"
          :model-value="appearance.mode"
          aria-label="明暗模式"
          @update:model-value="pickMode"
        >
          <ToggleGroupItem
            v-for="mode in MODES"
            :key="mode.id"
            class="mode-btn"
            :value="mode.id"
          >
            <component
              :is="ICONS[mode.id]"
              :size="12"
              :stroke-width="1.5"
              non-scaling-stroke
            />
            <span>{{ mode.label }}</span>
          </ToggleGroupItem>
        </ToggleGroupRoot>
      </div>
    </div>

    <div class="field">
      <div class="field-text">
        <div class="field-name">主题色</div>
      </div>
      <div class="field-ctl">
        <RadioGroupRoot
          class="swatches"
          :model-value="appearance.theme"
          aria-label="主题色"
          orientation="horizontal"
          @update:model-value="pickTheme"
        >
          <RadioGroupItem
            v-for="theme in THEMES"
            :key="theme.id"
            class="swatch"
            :value="theme.id"
            :style="swatchStyle(theme)"
            :title="`${theme.name} · ${theme.hint}`"
            :aria-label="theme.name"
          />
        </RadioGroupRoot>
      </div>
    </div>

    <div class="field">
      <div class="field-text">
        <div class="field-name">窗口材质</div>
        <div class="field-note">
          {{ materialState.supported ? "Mica，随壁纸取色" : "需要 Windows 11" }}
        </div>
      </div>
      <div class="field-ctl">
        <!-- Reka 的 Switch 走 modelValue，不是 checked：写成 checked 会被当成普通
             属性丢掉，回调也永远不触发。切换用 toggle 而不是回传的值 ——
             材质可能「偏好开着但没生效」，于是开关显示的是 active，回传值反而不是
             用户想翻的那个 -->
        <SwitchRoot
          class="switch"
          :model-value="materialState.active"
          :disabled="!materialState.supported"
          aria-label="窗口材质"
          @update:model-value="toggleMaterial()"
        >
          <SwitchThumb class="switch-thumb" />
        </SwitchRoot>
      </div>
    </div>

    <!-- 材质生效时置灰：两种透法互斥，材质已经提供了背衬，
         再叠一层半透明只会把它压暗。偏好本身保留，关掉材质就自动生效。 -->
    <div class="field">
      <div class="field-text">
        <div class="field-name">窗口透明</div>
        <div class="field-note">
          {{
            materialState.active
              ? "已由材质接管，关掉材质即生效"
              : "毛玻璃，模糊身后的窗口"
          }}
        </div>
      </div>
      <div class="field-ctl">
        <SwitchRoot
          class="switch"
          :model-value="appearance.translucent"
          :disabled="materialState.active"
          aria-label="窗口透明"
          @update:model-value="toggleTranslucent()"
        >
          <SwitchThumb class="switch-thumb" />
        </SwitchRoot>
      </div>
    </div>
  </div>
</template>
