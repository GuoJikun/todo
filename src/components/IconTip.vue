<script setup lang="ts">
import {
  TooltipArrow,
  TooltipContent,
  TooltipPortal,
  TooltipRoot,
  TooltipTrigger,
} from "reka-ui";

/**
 * 可样式化的提示气泡，替代原生 `title`。
 *
 * 用 Reka 而不是自己监听 mouseenter：悬浮延迟、键盘聚焦也触发、贴边翻转、
 * Esc 关闭、`aria-describedby` 的挂载都不用再写一遍。
 *
 * `as-child` 与 `TooltipPortal` 都不是可选项：
 * - 少了 as-child，`aria-describedby` 会挂在一层多出来的 span 上，
 *   读屏仍然读不到被描述的那个按钮；
 * - 少了 Portal，气泡会被任务行的 `overflow: hidden` 裁掉。
 */
defineProps<{ text: string }>();
</script>

<template>
  <TooltipRoot>
    <TooltipTrigger as-child>
      <slot />
    </TooltipTrigger>
    <TooltipPortal>
      <TooltipContent class="tip" side="top" :side-offset="7">
        {{ text }}
        <TooltipArrow class="tip-arrow" :width="9" :height="5" />
      </TooltipContent>
    </TooltipPortal>
  </TooltipRoot>
</template>
