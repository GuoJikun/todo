<script setup lang="ts">
import { Moon, Monitor, Sun } from "@lucide/vue";

import {
  appearance,
  MODES,
  setMode,
  setTheme,
  swatchStyle,
  THEMES,
  type ModePref,
} from "../preferences/theme";
import {
  materialState,
  toggleMaterial,
  toggleTranslucent,
} from "../preferences/material";

const ICONS = { light: Sun, dark: Moon, auto: Monitor } as const;

const pickMode = (mode: ModePref) => setMode(mode);
</script>

<template>
  <div class="settings-card">
    <div class="setting-field">
      <span class="setting-label">明暗</span>
      <div class="mode-seg">
        <button
          v-for="mode in MODES"
          :key="mode.id"
          class="mode-btn"
          :class="{ active: appearance.mode === mode.id }"
          type="button"
          :aria-pressed="appearance.mode === mode.id"
          @click="pickMode(mode.id)"
        >
          <component
            :is="ICONS[mode.id]"
            :size="12"
            :stroke-width="1.5"
            non-scaling-stroke
          />
          <span>{{ mode.label }}</span>
        </button>
      </div>
    </div>

    <div class="setting-field">
      <span class="setting-label">主题色</span>
      <div class="swatches">
        <button
          v-for="theme in THEMES"
          :key="theme.id"
          class="swatch"
          type="button"
          :class="{ active: appearance.theme === theme.id }"
          :style="swatchStyle(theme)"
          :title="`${theme.name} · ${theme.hint}`"
          :aria-label="theme.name"
          :aria-pressed="appearance.theme === theme.id"
          @click="setTheme(theme.id)"
        >
          <span class="swatch-dot" />
        </button>
      </div>
    </div>

    <!-- 这两个开关都直接改窗口本身，和上面的主题选择区分开，各占一行 -->
    <button
      class="toggle-row"
      type="button"
      role="switch"
      :aria-checked="materialState.active"
      :disabled="!materialState.supported"
      :title="
        materialState.supported
          ? 'Windows 11 的 Mica 材质，会随桌面壁纸取色'
          : '需要 Windows 11'
      "
      @click="toggleMaterial"
    >
      <span class="toggle-name">
        窗口材质
        <em v-if="!materialState.supported">需要 Windows 11</em>
        <em v-else>Mica，随壁纸取色</em>
      </span>
      <span class="switch" :class="{ on: materialState.active }" aria-hidden="true" />
    </button>

    <!-- 材质生效时置灰：两种透法互斥，材质已经提供了背衬，
         再叠一层半透明只会把它压暗。偏好本身保留，关掉材质就自动生效。 -->
    <button
      class="toggle-row"
      type="button"
      role="switch"
      :aria-checked="appearance.translucent"
      :disabled="materialState.active"
      :title="
        materialState.active
          ? '材质生效时由 Mica 提供背衬，不再叠加透明'
          : '让桌面壁纸透出来，没有模糊，Windows 10 也能用'
      "
      @click="toggleTranslucent"
    >
      <span class="toggle-name">
        窗口透明
        <em v-if="materialState.active">已由材质接管</em>
        <em v-else>透出壁纸，不模糊</em>
      </span>
      <span class="switch" :class="{ on: appearance.translucent }" aria-hidden="true" />
    </button>
  </div>
</template>
