import type { PiniaPluginContext } from "pinia";

import { saveState } from "../api/tasks";
import type { Task, TaskList } from "../types";
import type { useTodoStore } from "./todo";

/**
 * 插件拿到的 store 是泛型 Store<StateTree>，$patch 的入参退化成 any，
 * 直接写 store.$patch({ savedAt }) 通不过类型检查。这里把上下文收窄成真实的 store 类型，
 * 比在每个赋值处做一次 `as unknown as Record<string, unknown>` 强转干净得多。
 */
type TodoStore = ReturnType<typeof useTodoStore>;

/**
 * 自写的 Pinia 持久化插件：任务与列表一变，就把整份数据交给 Rust 写盘。
 *
 * 三个必须处理的问题：
 *
 * 1. 首次加载不能触发保存。插件在 store 创建时就挂上了，此时 tasks 还是空数组，
 *    若立刻保存就会用空列表覆盖磁盘上的真实数据。用 hydrated 标记挡住。
 *
 * 2. 只能对「数据本身」的变化作出反应。过滤条件、搜索词、错误提示也在 state 里，
 *    它们变化时不该写盘。用数组引用比较来区分——所以 store 里必须整体替换数组，
 *    不能 push/splice。（撤销栈的 push 不会换掉 tasks 引用，因此也不会误触发。）
 *
 * 3. 连续操作会并发调用 invoke。若不加队列，后一次 rename 可能先于前一次完成，
 *    最终落盘的是旧数据。这里用 promise 链把写入串成一条线。
 */
export function tauriPersist({ store }: PiniaPluginContext) {
  if (store.$id !== "todo") return;

  type PersistState = { tasks: Task[]; lists: TaskList[]; hydrated: boolean };

  // 收窄之后才能用 $patch 写回状态栏那几个字段
  const todo = store as unknown as TodoStore;

  let lastTasks: Task[] | null = null;
  let lastLists: TaskList[] | null = null;
  let queue: Promise<void> = Promise.resolve();
  /** 队列里还没落盘的写入数。排空才把 saving 收回，否则连点时状态栏会抖 */
  let pending = 0;

  const persist = (tasks: Task[], lists: TaskList[]) => {
    pending += 1;
    todo.$patch({ saving: true });

    queue = queue
      .then(() => saveState(tasks, lists))
      .then(() => {
        todo.$patch({ savedAt: Date.now(), error: null });
      })
      .catch((err: unknown) => {
        const message = err instanceof Error ? err.message : String(err);
        todo.$patch({ error: `保存失败：${message}` });
      })
      .then(() => {
        pending -= 1;
        if (pending === 0) todo.$patch({ saving: false });
      });
  };

  store.$subscribe(
    (_mutation, state) => {
      const current = state as unknown as PersistState;

      if (!current.hydrated) return;

      const tasksChanged = current.tasks !== lastTasks;
      const listsChanged = current.lists !== lastLists;
      if (!tasksChanged && !listsChanged) return;

      const isFirstObservation = lastTasks === null;
      lastTasks = current.tasks;
      lastLists = current.lists;

      // 加载完成后的第一次观测，数据本来就是从磁盘读来的，不必写回
      if (isFirstObservation) return;

      // 不能用 structuredClone：Pinia 的 state 是 reactive proxy，结构化克隆会抛
      // DataCloneError。JSON 往返拿到的才是可以安全跨线程序列化的纯对象。
      persist(
        JSON.parse(JSON.stringify(current.tasks)) as Task[],
        JSON.parse(JSON.stringify(current.lists)) as TaskList[],
      );
    },
    { detached: true, flush: "post" },
  );
}
