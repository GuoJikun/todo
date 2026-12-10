// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";

/**
 * 「跟随系统」这条路的单元测试。
 *
 * 为什么单测放在这一层：上一轮的真实故障是「点跟随系统没反应」，而当时前端
 * 组件测试是绿的——它只验到 `appearance.mode` 被改成 auto，没验到**解析出来的
 * 明暗到底从哪来**。所以这里盯住三件事：
 *
 * 1. auto 认的是 Rust 注入的系统明暗，不是 `matchMedia`（那个值可能被钉死）；
 * 2. 系统切换时 auto 要跟着重画；
 * 3. 用户显式选了浅色/深色时，系统怎么切都别去覆盖。
 */

vi.mock("../api/ipc", () => ({ isTauriRuntime: false }));
vi.mock("../api/preferences", () => ({
  saveAppearance: vi.fn(async () => {}),
}));

/** happy-dom 的 matchMedia 恒为 false，需要「系统是深色」时得自己塞一个 */
function stubMatchMedia(dark: boolean): void {
  window.matchMedia = vi.fn().mockReturnValue({
    matches: dark,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }) as unknown as typeof window.matchMedia;
}

beforeEach(() => {
  // 每个用例重新求值模块：`systemDark` 是在 import 时定下的，不重置就串味
  vi.resetModules();
  localStorage.clear();
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }) as unknown as typeof window.matchMedia;
  delete window.__TODO_BOOT__;

  const root = document.documentElement;
  delete root.dataset.mode;
  delete root.dataset.theme;
});

describe("系统明暗", () => {
  it("『跟随系统』认的是 Rust 注入的 systemDark，不是媒体查询", async () => {
    // 媒体查询一律 false（浅色），注入的却是深色：只有真按注入值算才是 dark
    window.__TODO_BOOT__ = { systemDark: true };

    const { resolveMode } = await import("./theme");

    expect(resolveMode("auto")).toBe("dark");
  });

  it("没有 Rust 注入时退回媒体查询", async () => {
    stubMatchMedia(true);

    const { resolveMode } = await import("./theme");

    expect(resolveMode("auto")).toBe("dark");
  });

  it("显式选了深色，就不受系统明暗影响", async () => {
    window.__TODO_BOOT__ = { systemDark: false };

    const { resolveMode } = await import("./theme");

    expect(resolveMode("dark")).toBe("dark");
    expect(resolveMode("light")).toBe("light");
  });

  it("系统切换时『跟随系统』跟着重画", async () => {
    window.__TODO_BOOT__ = { appearance: { mode: "auto" }, systemDark: false };

    const { initAppearance, setSystemDark } = await import("./theme");
    initAppearance();
    expect(document.documentElement.dataset.mode).toBe("light");

    setSystemDark(true);
    expect(document.documentElement.dataset.mode).toBe("dark");
  });

  it("用户显式选了浅色时，系统切到深色也不覆盖", async () => {
    window.__TODO_BOOT__ = { appearance: { mode: "light" }, systemDark: false };

    const { initAppearance, setSystemDark } = await import("./theme");
    initAppearance();
    expect(document.documentElement.dataset.mode).toBe("light");

    setSystemDark(true);
    // 系统那份状态已经记下了，只是不该动用户的界面
    expect(document.documentElement.dataset.mode).toBe("light");
    expect(document.documentElement.style.colorScheme).toBe("light");
  });

  it("系统明暗没变时不做无谓的重画", async () => {
    window.__TODO_BOOT__ = { appearance: { mode: "auto" }, systemDark: true };

    const { initAppearance, onModeChange, setSystemDark } = await import("./theme");
    initAppearance();

    const listener = vi.fn();
    onModeChange(listener);

    // 与当前值相同：调用方（Rust 的 ThemeChanged）有时会因为别的原因也发一次
    setSystemDark(true);
    expect(listener).not.toHaveBeenCalled();

    setSystemDark(false);
    expect(listener).toHaveBeenCalledWith("light");
  });
});
