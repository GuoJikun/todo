<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { Moon, Monitor, Palette, Sun } from "@lucide/vue";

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

const open = ref(false);
const shell = ref<HTMLElement | null>(null);

const toggle = () => (open.value = !open.value);

/** 点浮层外面就收起。用 pointerdown 而不是 click：按下即收，手感更跟手 */
function onPointerDown(event: PointerEvent) {
  if (!open.value) return;
  const target = event.target;
  if (!(target instanceof Node)) return;
  if (shell.value && !shell.value.contains(target)) open.value = false;
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && open.value) open.value = false;
}

onMounted(() => {
  document.addEventListener("pointerdown", onPointerDown);
  window.addEventListener("keydown", onKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", onPointerDown);
  window.removeEventListener("keydown", onKeydown);
});

const pickMode = (mode: ModePref) => setMode(mode);
</script>

<template>
  <div ref="shell" class="theme-menu">
    <button
      class="win-btn"
      type="button"
      :aria-expanded="open"
      aria-haspopup="dialog"
      aria-label="外观与主题"
      title="外观与主题"
      @click="toggle"
    >
      <Palette :size="15" :stroke-width="1.4" non-scaling-stroke />
    </button>

    <div v-if="open" class="theme-pop" role="dialog" aria-label="外观设置">
      <span class="theme-pop-label">外观</span>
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

      <span class="theme-pop-label">主题色</span>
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

      <span class="theme-pop-label">窗口材质</span>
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
          Mica
          <em v-if="!materialState.supported">需要 Windows 11</em>
        </span>
        <span
          class="switch"
          :class="{ on: materialState.active }"
          aria-hidden="true"
        />
      </button>
    </div>
  </div>
</template>
