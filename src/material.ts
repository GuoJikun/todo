import { reactive } from "vue";

import { isTauriRuntime, setWindowMaterial, windowMaterialSupported } from "./api";
import { appearance, onModeChange, resolveMode, setMaterial } from "./theme";

/**
 * 材质状态。
 *
 * 三个字段管三件不同的事，混在一起就会互相覆盖：
 *
 * - `supported` 系统给不给。Mica 只有 Windows 11 有，老系统上开关要禁用。
 * - `active`    此刻是不是真的透。它同时取决于系统支不支持、用户开没开，
 *               以及 Rust 那边调用有没有成功。
 * - 用户想不想要则存在 appearance.material 里，跟着其余外观偏好走。
 */
export const materialState = reactive({
  supported: true,
  active: false,
});

/**
 * 写 `<html data-material>`，界面要不要切透明版式只认这个属性。
 *
 * 必须和真实生效情况一致：材质没开成却把界面弄透明，露出来的就是
 * 一块没有背衬的窗口底色，比不透明还难看。
 */
function paint(active: boolean): void {
  materialState.active = active;
  document.documentElement.dataset.material = active ? "on" : "off";
}

/**
 * 把偏好和当前明暗一起推给 Rust。
 *
 * 明暗每次都要带上：Mica 取深色还是浅色由窗口的 immersive dark mode 决定，
 * 只在启动时设一次的话，用户切主题之后材质色调会停在旧的那套上。
 */
async function sync(dark: boolean): Promise<void> {
  if (!materialState.supported) return;
  const active = await setWindowMaterial(appearance.material, dark);
  paint(active);
}

/**
 * 启动时调用一次，且要早于 Vue 挂载。
 *
 * 早于挂载是为了不出现「先画一帧不透明、再跳成玻璃」：这段 await 期间
 * body 还是空的，切换用户看不见。
 */
export async function initMaterial(): Promise<void> {
  if (!isTauriRuntime) {
    // 浏览器里跑 dev 没有窗口可谈，直接按不支持处理
    materialState.supported = false;
    paint(false);
    return;
  }

  materialState.supported = await windowMaterialSupported();
  await sync(resolveMode(appearance.mode) === "dark");

  // 用户切明暗、或「跟随系统」下系统自己切了，都要重设一次材质色调
  onModeChange((mode) => void sync(mode === "dark"));
}

/**
 * 开关材质。
 *
 * 先落偏好再调 Rust：如果调用失败，偏好会在下面回退，
 * 免得下次启动又按一个开不起来的偏好空转一遍。
 */
export async function toggleMaterial(): Promise<void> {
  if (!materialState.supported) return;

  const want = !appearance.material;
  setMaterial(want);

  const active = await setWindowMaterial(want, resolveMode(appearance.mode) === "dark");
  paint(active);

  if (want && !active) setMaterial(false);
}
