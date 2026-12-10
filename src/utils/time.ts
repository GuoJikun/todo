/**
 * 时间工具。都是纯函数，不依赖 Tauri 也不依赖界面。
 */

/** 本地时区某天的 00:00，返回 Unix 秒 */
export const startOfDay = (offsetDays = 0): number => {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  d.setDate(d.getDate() + offsetDays);
  return Math.floor(d.getTime() / 1000);
};

/** 当前时刻的 Unix 秒 */
export const nowSecs = (): number => Math.floor(Date.now() / 1000);
