/**
 * 这一层是前端与 Rust 之间唯一的边界：`src/api/` 下每个文件对应
 * `src-tauri/src/commands.rs` 里的一组命令，函数体里出现 `invoke` 的只能在这里。
 *
 * 在纯浏览器里跑 `pnpm dev` 时没有 Tauri 运行时，invoke 会直接抛错，
 * 所以任务数据那条路降级到内存实现（`mock.ts`）——调样式不必每次都等 Rust 编译。
 *
 * 各模块自己 `import { invoke } from "@tauri-apps/api/core"`，不从本文件转一手：
 * 多一层转发只会让「这个函数到底调了哪个命令」更难找。本文件只放边界层的公共零件。
 */
export const isTauriRuntime =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** mock 用的延时，让界面在浏览器里也有真实的异步节奏 */
export const wait = (ms = 120): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms));

/**
 * 深拷贝。不依赖 structuredClone：Pinia 的 state 是 reactive proxy，
 * 结构化克隆会抛 DataCloneError。
 */
export const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;
