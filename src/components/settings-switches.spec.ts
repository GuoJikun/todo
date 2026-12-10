// @vitest-environment happy-dom

import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";

/**
 * 设置页开关的回归测试。
 *
 * 起因：把开关从手写 `button` 换成 Reka 的 `SwitchRoot` 时，绑定写成了
 * `:checked` / `@update:checked`。Reka 这一版只认 `modelValue`，多出来的
 * 属性被当成普通 attr 丢掉，回调永远不触发 —— 开关看着能点，实际什么也没做，
 * 而 `vue-tsc` 因为组件 props 类型里有索引签名，一声不响地放过了。
 *
 * 所以这里不看构建结果，直接点一下，断言偏好真的翻了。
 */

vi.mock("../api/ipc", () => ({ isTauriRuntime: true }));

vi.mock("../api/window", () => ({
  windowMaterialSupported: vi.fn(async () => true),
  // 返回值语义是「材质最后是否真的生效」：关掉材质就该回 false，
  // 一律返回 true 会让状态永远停在「已生效」，测不出回退
  setWindowBackdrop: vi.fn(async (material: boolean) => material),
}));

vi.mock("../api/preferences", () => ({
  saveAppearance: vi.fn(async () => {}),
  saveBehavior: vi.fn(async () => {}),
}));

const { appearance, setMaterial, setMode, setTranslucent } = await import(
  "../preferences/theme"
);
const { initMaterial, materialState } = await import("../preferences/material");
const { autostartState, behavior } = await import("../preferences/behavior");
const AppearanceSettings = (await import("./AppearanceSettings.vue")).default;
const BehaviorSettings = (await import("./BehaviorSettings.vue")).default;

/** 每个用例从「材质关、透明关、开关都可用」这个干净状态起步 */
async function reset() {
  localStorage.clear();
  setMaterial(false);
  setTranslucent(false);
  behavior.autostart = true;
  behavior.startMinimized = false;
  autostartState.available = true;
  await initMaterial();
}

beforeEach(reset);

/** 点第 n 个 `.switch`。Reka 的根节点就是 button，直接 trigger 即可 */
async function clickSwitch(wrapper: ReturnType<typeof mount>, index: number) {
  const switches = wrapper.findAll(".switch");
  expect(switches.length).toBeGreaterThan(index);
  await switches[index].trigger("click");
  await flushPromises();
}

describe("外观页的开关", () => {
  it("点「窗口材质」能真正改掉偏好", async () => {
    setMaterial(true);
    await initMaterial();

    const wrapper = mount(AppearanceSettings);
    expect(materialState.active).toBe(true);

    await clickSwitch(wrapper, 0);

    expect(appearance.material).toBe(false);
    expect(materialState.active).toBe(false);
    // data-state 是样式唯一的钩子，翻转后必须跟着变，否则视觉上还是「开」
    expect(wrapper.findAll(".switch")[0].attributes("data-state")).toBe(
      "unchecked",
    );
  });

  it("点「窗口透明」能真正改掉偏好", async () => {
    const wrapper = mount(AppearanceSettings);
    expect(appearance.translucent).toBe(false);

    await clickSwitch(wrapper, 1);

    expect(appearance.translucent).toBe(true);
    expect(wrapper.findAll(".switch")[1].attributes("data-state")).toBe(
      "checked",
    );
  });

  it("材质生效时透明开关是禁用的，点了也不改偏好", async () => {
    setMaterial(true);
    await initMaterial();

    const wrapper = mount(AppearanceSettings);
    expect(materialState.active).toBe(true);
    expect(wrapper.findAll(".switch")[1].attributes("disabled")).toBeDefined();

    await clickSwitch(wrapper, 1);

    expect(appearance.translucent).toBe(false);
  });
});

describe("行为页的开关", () => {
  it("点「开机自启」能真正改掉偏好", async () => {
    const wrapper = mount(BehaviorSettings);

    await clickSwitch(wrapper, 0);

    expect(behavior.autostart).toBe(false);
  });

  it("点「启动时最小化」能真正改掉偏好", async () => {
    const wrapper = mount(BehaviorSettings);

    await clickSwitch(wrapper, 1);

    expect(behavior.startMinimized).toBe(true);
  });
});

describe("明暗分段控件", () => {
  it("点「跟随系统」能把偏好切到 auto", async () => {
    setMode("light");

    const wrapper = mount(AppearanceSettings);
    const auto = wrapper
      .findAll(".mode-btn")
      .find((btn) => btn.text().includes("跟随系统"));
    expect(auto).toBeTruthy();

    await auto!.trigger("click");
    await flushPromises();

    expect(appearance.mode).toBe("auto");
    expect(auto!.attributes("data-state")).toBe("on");
  });
});
