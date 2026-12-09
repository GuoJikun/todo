<template>
  <div class="dialog-backdrop">
    <section
      class="dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-title"
      tabindex="-1"
    >
      <header class="dialog-header">
        <h2 id="update-title">检查更新</h2>
      </header>

      <div class="dialog-body">
        <p class="version-line">
          <span>当前版本</span>
          <strong>{{ update.version || "—" }}</strong>
        </p>

        <div v-if="update.phase === 'checking'" class="status">
          <span class="spinner" aria-hidden="true" />
          <span>正在检查更新…</span>
        </div>

        <div v-else-if="update.phase === 'up-to-date'" class="status">
          <span class="mark ok" aria-hidden="true">
            <Check :size="13" :stroke-width="3" />
          </span>
          <span>已是最新版本</span>
        </div>

        <template v-else-if="update.phase === 'available' && update.info">
          <div class="status">
            <strong class="new-version">发现新版本 v{{ update.info.version }}</strong>
          </div>
          <div v-if="update.info.bodyHtml" class="notes-block">
            <h3>更新内容</h3>
            <!-- 正文由 Rust 侧渲染成安全 HTML：文本已转义，链接只留文字，图片已丢弃 -->
            <div class="notes" v-html="update.info.bodyHtml" />
          </div>
        </template>

        <template v-else-if="update.phase === 'downloading'">
          <div class="status">
            <span class="spinner" aria-hidden="true" />
            <span>正在下载更新</span>
            <span v-if="update.total" class="percent">{{ percent }}%</span>
          </div>
          <div class="track">
            <div
              class="fill"
              :class="{ pending: !update.total }"
              :style="update.total ? { width: `${percent}%` } : undefined"
            />
          </div>
          <p class="detail">
            {{ formatBytes(update.received) }}
            <template v-if="update.total"> / {{ formatBytes(update.total) }}</template>
          </p>
        </template>

        <div v-else-if="update.phase === 'ready'" class="status">
          <span class="mark ok" aria-hidden="true">
            <Check :size="13" :stroke-width="3" />
          </span>
          <div>
            <strong>下载完成</strong>
            <p class="hint">点「安装并重启」，装完会自动打开新版本。</p>
          </div>
        </div>

        <div v-else-if="update.phase === 'error'" class="status error">
          <span class="mark bad" aria-hidden="true">
            <TriangleAlert :size="13" :stroke-width="2.4" />
          </span>
          <div>
            <strong>更新失败</strong>
            <p class="hint">{{ update.error }}</p>
          </div>
        </div>
      </div>

      <footer class="dialog-actions">
        <template v-if="update.phase === 'error'">
          <button type="button" class="btn" @click="check">重试</button>
          <button ref="closeButton" type="button" class="btn primary" @click="closeUpdateDialog">
            关闭
          </button>
        </template>

        <!-- 下载中不给关闭：要么等它下完，要么显式点取消 -->
        <template v-else-if="update.phase === 'downloading'">
          <button type="button" class="btn" @click="cancelDownload">取消下载</button>
        </template>

        <template v-else-if="update.phase === 'ready'">
          <button type="button" class="btn" @click="closeUpdateDialog">稍后</button>
          <button ref="closeButton" type="button" class="btn primary" @click="install">
            安装并重启
          </button>
        </template>

        <template v-else-if="update.phase === 'available'">
          <button type="button" class="btn" @click="closeUpdateDialog">稍后</button>
          <button ref="closeButton" type="button" class="btn primary" @click="download">
            下载更新
          </button>
        </template>

        <!-- idle / checking / up-to-date：只给一个关闭 -->
        <template v-else>
          <button ref="closeButton" type="button" class="btn primary" @click="closeUpdateDialog">
            关闭
          </button>
        </template>
      </footer>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { Check, TriangleAlert } from "@lucide/vue";

import { useModalDialog } from "../utils/dialog-modal";
import {
  cancelDownload,
  check,
  closeUpdateDialog,
  download,
  formatBytes,
  install,
  progressPercent,
  update,
} from "../update";

const closeButton = ref<HTMLElement | null>(null);

const percent = computed(() => progressPercent(update.received, update.total));

// 只认底部按钮关窗：Esc 与遮罩都不关，免得误触把正在下载的更新丢掉
useModalDialog(closeButton);
</script>

<style scoped>
.version-line {
  display: flex;
  gap: 8px;
  margin: 0 0 10px;
  font-size: 12px;
}

.version-line strong {
  color: var(--text);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.status {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 36px;
  line-height: 1.6;
}

.new-version {
  color: var(--accent);
  font-weight: 600;
}

/* 圆形状态标：勾与感叹号各一套底色，和文字色一起区分成功与失败 */
.mark {
  width: 22px;
  height: 22px;
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
}

.mark.ok {
  background: var(--accent-soft);
  color: var(--accent);
}

.mark.bad {
  background: color-mix(in oklab, var(--danger) 16%, transparent);
  color: var(--danger);
}

.error strong {
  color: var(--danger);
}

.error .hint {
  color: var(--danger);
}

.hint {
  margin: 4px 0 0;
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.spinner {
  width: 16px;
  height: 16px;
  flex: none;
  border: 2px solid var(--border);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: update-spin 0.7s linear infinite;
}

@keyframes update-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .spinner {
    animation: none;
  }
}

.percent {
  margin-left: auto;
  font-size: 12px;
  color: var(--text);
  font-variant-numeric: tabular-nums;
}

.track {
  height: 6px;
  margin-top: 10px;
  overflow: hidden;
  background: var(--border);
  border-radius: 3px;
}

.fill {
  width: 0;
  height: 100%;
  background: var(--accent);
  border-radius: 3px;
  transition: width 0.2s ease;
}

/* 服务器没给 Content-Length 时只知道「在涨」，改成来回扫的一段 */
.fill.pending {
  width: 40%;
  animation: update-scan 1.1s ease-in-out infinite;
}

@keyframes update-scan {
  0% {
    transform: translateX(-100%);
  }
  100% {
    transform: translateX(250%);
  }
}

@media (prefers-reduced-motion: reduce) {
  .fill.pending {
    width: 100%;
    animation: none;
    opacity: 0.4;
  }
}

.detail {
  margin: 6px 0 0;
  font-size: 12px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}

/* 说明较长时在弹窗内部滚动，不把对话框撑到视口之外 */
.notes-block {
  margin-top: 12px;
}

.notes-block h3 {
  margin: 0 0 6px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
}

.notes {
  max-height: min(260px, 42vh);
  overflow: auto;
  padding: 10px 12px;
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.65;
  overflow-wrap: anywhere;
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: 8px;
}

/* v-html 生成的节点不在 scoped 的作用域里，只能靠 :deep 命中 */
.notes :deep(p) {
  margin: 0 0 8px;
}

.notes :deep(p:last-child),
.notes :deep(ul:last-child),
.notes :deep(ol:last-child),
.notes :deep(pre:last-child),
.notes :deep(table:last-child) {
  margin-bottom: 0;
}

.notes :deep(h1),
.notes :deep(h2),
.notes :deep(h3),
.notes :deep(h4),
.notes :deep(h5),
.notes :deep(h6) {
  margin: 12px 0 6px;
  color: var(--text);
  font-size: 12.5px;
  font-weight: 600;
}

/* Release 正文里的 h1/h2 是版本号与文档标题，比小节（###）高半档 */
.notes :deep(h1),
.notes :deep(h2) {
  font-size: 13.5px;
}

.notes :deep(h1:first-child),
.notes :deep(h2:first-child),
.notes :deep(h3:first-child) {
  margin-top: 0;
}

.notes :deep(ul),
.notes :deep(ol) {
  margin: 0 0 8px;
  padding-left: 20px;
}

.notes :deep(li) {
  margin: 2px 0;
}

.notes :deep(blockquote) {
  margin: 0 0 8px;
  padding-left: 10px;
  border-left: 3px solid var(--border);
  color: var(--text-muted);
}

.notes :deep(code) {
  padding: 1px 4px;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 11.5px;
  background: color-mix(in oklab, var(--text) 8%, transparent);
  border-radius: 4px;
}

.notes :deep(pre) {
  margin: 0 0 8px;
  padding: 8px 10px;
  overflow-x: auto;
  background: var(--surface-solid);
  border: 1px solid var(--border);
  border-radius: 6px;
}

.notes :deep(pre code) {
  padding: 0;
  font-size: 11.5px;
  line-height: 1.55;
  white-space: pre;
}

.notes :deep(hr) {
  margin: 10px 0;
  border: 0;
  border-top: 1px solid var(--border);
}

.notes :deep(del) {
  opacity: 0.7;
}

.notes :deep(table) {
  margin: 0 0 8px;
  border-collapse: collapse;
  font-size: 11.5px;
}

.notes :deep(th),
.notes :deep(td) {
  padding: 4px 8px;
  border: 1px solid var(--border);
  text-align: left;
}

.notes :deep(th) {
  color: var(--text);
  font-weight: 600;
  background: color-mix(in oklab, var(--text) 6%, transparent);
}

.notes :deep(.al) {
  text-align: left;
}

.notes :deep(.ac) {
  text-align: center;
}

.notes :deep(.ar) {
  text-align: right;
}

.notes :deep(.task) {
  margin-right: 4px;
  color: var(--text-muted);
}
</style>
