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
} from "../theme";
import { materialState, toggleMaterial } from "../material";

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

    <!-- 整行可点：这是这一组里唯一会直接影响窗口外观的开关，单列一行更显眼 -->
    <button
      class="material-row"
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
      <span class="material-name">
        窗口材质
        <em v-if="!materialState.supported">需要 Windows 11</em>
        <em v-else>Mica，随壁纸取色</em>
      </span>
      <span class="switch" :class="{ on: materialState.active }" aria-hidden="true" />
    </button>
  </div>
</template>
