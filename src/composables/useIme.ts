import { ref } from "vue";

/**
 * 中文输入法确认候选时的那次回车，不该被当成「提交 / 保存」。
 *
 * 只判断 `event.isComposing` 不够：实测微软拼音确认候选时，compositionend
 * 会先于 keydown 触发，此刻 isComposing 已经变回 false，回车就穿过去了。
 * 所以加三道防线：组字状态、keyCode 229（IME 处理中的约定值）、以及
 * 组字结束后很短的一个时间窗。
 */
export function useImeGuard() {
  const composing = ref(false);
  let endedAt = 0;

  function onCompositionStart() {
    composing.value = true;
  }

  function onCompositionEnd() {
    composing.value = false;
    endedAt = Date.now();
  }

  /** 这次回车是否属于输入法操作，是则调用方应直接忽略 */
  function isImeEnter(event: KeyboardEvent): boolean {
    return (
      composing.value ||
      event.isComposing ||
      event.keyCode === 229 ||
      Date.now() - endedAt < 120
    );
  }

  return { onCompositionStart, onCompositionEnd, isImeEnter };
}
