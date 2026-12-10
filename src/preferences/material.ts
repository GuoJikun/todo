import { reactive } from "vue";

import { isTauriRuntime } from "../api/ipc";
import { setWindowBackdrop, windowMaterialSupported } from "../api/window";
import {
  appearance,
  onModeChange,
  resolveMode,
  setMaterial,
  setTranslucent,
} from "./theme";

/**
 * 窗口背衬状态。
 *
 * 这个模块一开始只管材质，现在同时管「材质」和「毛玻璃」——两者都在
 * 决定窗口背衬与 WebView2 的底色，分开管必然互相覆盖。
 *
 * 三个字段管三件不同的事，混在一起就会互相覆盖：
 *
 * - `supported` 系统给不给材质。Mica 只有 Windows 11 有，老系统上开关要禁用。
 *               它**不影响**毛玻璃：那条路用的是 Acrylic，Win10 1809 起就有。
 * - `active`    材质此刻是不是真的生效。取决于系统支不支持、用户开没开，
 *               以及 Rust 那边调用有没有成功。
 * - 用户想不想要则存在 appearance 里（material / translucent），跟着其余
 *   外观偏好一起落盘。
 */
export const materialState = reactive({
  supported: true,
  active: false,
});

/**
 * 把当前状态写到 `<html>` 上，界面要不要切透明版式只认这两个属性。
 *
 * 必须和真实生效情况一致：材质没开成却把界面弄透明，露出来的就是
 * 一块没有背衬的窗口底色，比不透明还难看。
 *
 * 两个属性互斥：材质生效时 `data-translucent` 一律 off。材质透的是 DWM
 * 画的壁纸取样，本来就不需要界面再铺底色；这时候再叠一层半透明，
 * 只会把材质压暗。
 */
function paint(materialActive: boolean): void {
  materialState.active = materialActive;

  const root = document.documentElement;
  root.dataset.material = materialActive ? "on" : "off";
  root.dataset.translucent =
    !materialActive && appearance.translucent ? "on" : "off";
}

/**
 * 把偏好和当前明暗一起推给 Rust。
 *
 * 明暗每次都要带上：Mica 取深色还是浅色由窗口的 immersive dark mode 决定，
 * 只在启动时设一次的话，用户切主题之后材质色调会停在旧的那套上。
 *
 * 系统不支持材质时也要发：纯透明不依赖系统接口，不能因为 Mica 用不了
 * 就连带把它一起跳过。
 */
async function sync(dark: boolean): Promise<void> {
  if (!isTauriRuntime) return;

  const active = await setWindowBackdrop(
    materialState.supported && appearance.material,
    appearance.translucent,
    dark,
  );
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

  await sync(resolveMode(appearance.mode) === "dark");

  if (want && !materialState.active) setMaterial(false);
}

/**
 * 开关毛玻璃。
 *
 * 不看系统版本：它走 Acrylic，Win10 1809 起就有，这正是它相对材质存在的
 * 意义。浏览器里跑 dev 时没有窗口可谈，直接忽略。
 */
export async function toggleTranslucent(): Promise<void> {
  if (!isTauriRuntime) return;

  setTranslucent(!appearance.translucent);
  await sync(resolveMode(appearance.mode) === "dark");
}
