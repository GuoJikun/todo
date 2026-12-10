import { defineStore } from "pinia";

import { loadTasks } from "../api";
import type { Counts, Filter, Priority, Repeat, Snapshot, Task, TaskList } from "../types";
import { ALL_LISTS_ID, DEFAULT_LIST_ID } from "../types";

const nowSecs = () => Math.floor(Date.now() / 1000);
const toMessage = (err: unknown) => (err instanceof Error ? err.message : String(err));

/** 撤销栈上限。50 步足够覆盖误操作，再多只会占内存。 */
const HISTORY_LIMIT = 50;

/**
 * 生成任务 id。
 *
 * 不用自增数字：id 会留在 Rust 侧的提醒去重记录里，删掉最大 id 的任务
 * 再新建一条就会拿到同一个号，新任务于是继承了「今天已经提醒过」，
 * 当天什么都不弹。uuid 不存在这个问题。
 *
 * `crypto.randomUUID` 只在安全上下文里可用，`getRandomValues` 到处都有，
 * 所以留一条降级路径——浏览器里调样式时不该因为拿不到 id 而崩掉。
 */
function newId(): string {
  const webCrypto = globalThis.crypto;

  if (typeof webCrypto?.randomUUID === "function") return webCrypto.randomUUID();

  const bytes = new Uint8Array(16);
  if (typeof webCrypto?.getRandomValues === "function") webCrypto.getRandomValues(bytes);
  else for (let i = 0; i < bytes.length; i += 1) bytes[i] = Math.floor(Math.random() * 256);

  bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
  bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant 10

  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0"));
  return [
    hex.slice(0, 4).join(""),
    hex.slice(4, 6).join(""),
    hex.slice(6, 8).join(""),
    hex.slice(8, 10).join(""),
    hex.slice(10).join(""),
  ].join("-");
}

const cloneTasks = (tasks: Task[]): Task[] => JSON.parse(JSON.stringify(tasks)) as Task[];
const cloneLists = (lists: TaskList[]): TaskList[] =>
  JSON.parse(JSON.stringify(lists)) as TaskList[];

/**
 * 把任务限定在当前选中的列表内。ALL_LISTS_ID 表示不限制。
 *
 * 一律返回新数组：getter 里会就地 sort，若直接把 state.tasks 交出去，
 * 排序会改写原数组，既污染状态也让 Pinia 的变更追踪误判。
 */
const scopeTasks = (tasks: Task[], listId: number): Task[] =>
  listId === ALL_LISTS_ID ? tasks.slice() : tasks.filter((task) => task.listId === listId);

/** 标签清洗：去空白、去重复、限长。与 Rust 侧 clean_tags 保持一致。 */
function cleanTags(tags: string[]): string[] {
  const out: string[] = [];
  for (const raw of tags) {
    const text = raw.trim().replace(/^#+/, "").trim();
    if (!text || text.length > 24) continue;
    const lowered = text.toLowerCase();
    if (out.some((keep) => keep.toLowerCase() === lowered)) continue;
    out.push(text);
    if (out.length >= 8) break;
  }
  return out;
}

/**
 * 前端是状态的唯一权威，Rust 只负责把整份数据写进磁盘。
 *
 * 约定：修改任务或列表一律整体替换数组引用（不做 push/splice）。
 * 持久化插件靠引用比较判断"这次变化是否需要写盘"，
 * 原地修改会让它看不见变化。
 */
export const useTodoStore = defineStore("todo", {
  state: () => ({
    tasks: [] as Task[],
    lists: [] as TaskList[],
    filter: "all" as Filter,
    /** 搜索词，匹配标题与标签 */
    query: "",
    /** 只显示带这个标签的任务。null 表示不筛 */
    activeTag: null as string | null,
    /** 当前列表。ALL_LISTS_ID 表示"全部任务" */
    activeListId: ALL_LISTS_ID as number,
    /** 首次加载完成前不落盘，否则会用空数组覆盖已有数据 */
    hydrated: false,
    loading: false,
    error: null as string | null,
    notice: null as string | null,
    savedAt: 0 as number,
    /** 撤销 / 重做栈。存的是纯数据快照，不是响应式引用。 */
    past: [] as Snapshot[],
    future: [] as Snapshot[],
  }),

  getters: {
    scoped: (state): Task[] => scopeTasks(state.tasks, state.activeListId),

    /** 统计只针对当前列表，不含搜索条件——否则边打字数字边跳，反而看不清 */
    counts: (state): Counts => {
      const list = scopeTasks(state.tasks, state.activeListId);
      let done = 0;
      for (const task of list) if (task.done) done += 1;
      return { all: list.length, active: list.length - done, done };
    },

    /**
     * 未完成在前；组内按手动顺序（order 越大越靠前），
     * 再退回创建时间，保证没被拖动过的任务也是"新建的在上"。
     */
    visible: (state): Task[] => {
      const query = state.query.trim().toLowerCase();
      let list = scopeTasks(state.tasks, state.activeListId);

      if (state.filter === "active") list = list.filter((task) => !task.done);
      else if (state.filter === "done") list = list.filter((task) => task.done);

      if (state.activeTag) {
        const wanted = state.activeTag.toLowerCase();
        list = list.filter((task) =>
          task.tags.some((tag) => tag.toLowerCase() === wanted),
        );
      }

      if (query) {
        list = list.filter(
          (task) =>
            task.title.toLowerCase().includes(query) ||
            task.tags.some((tag) => tag.toLowerCase().includes(query)),
        );
      }

      return list.sort(
        (a, b) =>
          Number(a.done) - Number(b.done) ||
          b.order - a.order ||
          b.createdAt - a.createdAt ||
          a.id.localeCompare(b.id),
      );
    },

    canUndo: (state): boolean => state.past.length > 0,
    canRedo: (state): boolean => state.future.length > 0,

    /** 当前列表下所有出现过的标签，用于搜索建议与筛选 */
    allTags: (state): string[] => {
      const seen = new Map<string, string>();
      for (const task of scopeTasks(state.tasks, state.activeListId)) {
        for (const tag of task.tags) {
          const key = tag.toLowerCase();
          if (!seen.has(key)) seen.set(key, tag);
        }
      }
      return [...seen.values()].sort((a, b) => a.localeCompare(b));
    },
  },

  actions: {
    async load() {
      this.loading = true;
      this.error = null;

      try {
        const result = await loadTasks();
        this.tasks = result.tasks;
        this.lists = result.lists;
        this.notice = result.notice;

        // 启动落在「全部任务」：按列表落点会让用户以为默认清单里的任务丢了
        this.activeListId = ALL_LISTS_ID;
      } catch (err) {
        this.error = `读取任务失败：${toMessage(err)}`;
      } finally {
        // 失败也要放开写入，否则用户后续操作全都丢了
        this.hydrated = true;
        this.loading = false;
      }
    },

    // ---------------------------------------------------------------- 撤销重做

    /**
     * 在真正改动数据之前调用，把当前状态压进撤销栈。
     *
     * 必须放在「确认要改」之后：没有实际变化时压栈，会让用户按一次撤销毫无反应。
     */
    pushHistory() {
      this.past.push({ tasks: cloneTasks(this.tasks), lists: cloneLists(this.lists) });
      if (this.past.length > HISTORY_LIMIT) this.past.shift();
      this.future = [];
    },

    undo() {
      const prev = this.past.pop();
      if (!prev) return;
      this.future.push({ tasks: cloneTasks(this.tasks), lists: cloneLists(this.lists) });
      this.tasks = prev.tasks;
      this.lists = prev.lists;
      this.clampActiveList();
    },

    redo() {
      const next = this.future.pop();
      if (!next) return;
      this.past.push({ tasks: cloneTasks(this.tasks), lists: cloneLists(this.lists) });
      this.tasks = next.tasks;
      this.lists = next.lists;
      this.clampActiveList();
    },

    /**
     * 撤销可能把「刚刚新建的列表」一起撤掉，此时 activeListId 指向一个
     * 已经不存在的列表，界面会空白但侧边栏没有任何高亮项。回落到全部任务。
     */
    clampActiveList() {
      if (
        this.activeListId !== ALL_LISTS_ID &&
        this.activeListId !== DEFAULT_LIST_ID &&
        !this.lists.some((list) => list.id === this.activeListId)
      ) {
        this.activeListId = ALL_LISTS_ID;
      }

      // 标签筛选同理：撤销可能把带这个标签的任务撤没了，筛选栏会挂在空结果上
      this.clampActiveTag();
    },

    // ---------------------------------------------------------------- 任务操作

    add(title: string) {
      const text = title.trim();
      if (!text) return;

      this.pushHistory();
      const ts = nowSecs();
      const maxOrder = this.tasks.reduce((max, task) => Math.max(max, task.order), 0);

      this.tasks = [
        {
          id: newId(),
          title: text,
          done: false,
          completedAt: null,
          createdAt: ts,
          updatedAt: ts,
          remindAt: null,
          repeat: "once",
          priority: "normal",
          tags: [],
          dueAt: null,
          listId: this.targetListId(),
          order: maxOrder + 1,
        },
        ...this.tasks,
      ];
    },

    toggle(id: string) {
      if (!this.tasks.some((task) => task.id === id)) return;
      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id
          ? { ...task, done: !task.done, completedAt: task.done ? null : ts, updatedAt: ts }
          : task,
      );
    },

    remove(id: string) {
      if (!this.tasks.some((task) => task.id === id)) return;
      this.pushHistory();
      this.tasks = this.tasks.filter((task) => task.id !== id);
      this.clampActiveTag();
    },

    rename(id: string, title: string) {
      const text = title.trim();
      const current = this.tasks.find((task) => task.id === id);
      if (!current || !text || current.title === text) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id ? { ...task, title: text, updatedAt: ts } : task,
      );
    },

    setPriority(id: string, priority: Priority) {
      const current = this.tasks.find((task) => task.id === id);
      if (!current || current.priority === priority) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id ? { ...task, priority, updatedAt: ts } : task,
      );
    },

    setTags(id: string, tags: string[]) {
      const current = this.tasks.find((task) => task.id === id);
      if (!current) return;

      const next = cleanTags(tags);
      if (next.join("\u0000") === current.tags.join("\u0000")) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id ? { ...task, tags: next, updatedAt: ts } : task,
      );
    },

    /** dueAt 是本地当天 00:00 的 Unix 秒；null 表示清除 */
    setDue(id: string, dueAt: number | null) {
      const current = this.tasks.find((task) => task.id === id);
      if (!current || current.dueAt === dueAt) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id ? { ...task, dueAt, updatedAt: ts } : task,
      );
    },

    /**
     * 设置或清除提醒。
     *
     * `at` 是绝对的 Unix 秒；`repeat` 为 daily 时只取它的时分，每天重复。
     * 两者一起提交，因为它们共同定义「什么时候响」——分两次写会出现
     * 「已改成每日，但时刻还是上一个」的中间态，并在中间态落一次盘。
     */
    setRemind(id: string, at: number | null, repeat: Repeat) {
      const current = this.tasks.find((task) => task.id === id);
      if (!current) return;

      const nextAt = at === null ? null : Math.max(1, Math.round(at));
      const nextRepeat: Repeat = nextAt === null ? "once" : repeat;
      if (current.remindAt === nextAt && current.repeat === nextRepeat) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id
          ? { ...task, remindAt: nextAt, repeat: nextRepeat, updatedAt: ts }
          : task,
      );
    },

    /** 只改重复方式，保留已选的时刻。界面上「每天 / 一次」就地切换时用 */
    setRepeat(id: string, repeat: Repeat) {
      const current = this.tasks.find((task) => task.id === id);
      if (!current || current.remindAt === null || current.repeat === repeat) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id ? { ...task, repeat, updatedAt: ts } : task,
      );
    },

    /**
     * 清掉当前范围内的已完成任务。
     *
     * 只清当前列表能看到的那些，而不是整库：用户在「工作」列表里点清除，
     * 不该把他「家里」的已完成也一起抹掉。可撤销，误点的代价只有一步。
     */
    clearCompleted() {
      const scope = this.activeListId;
      const targets = new Set(
        this.tasks
          .filter((task) => task.done && (scope === ALL_LISTS_ID || task.listId === scope))
          .map((task) => task.id),
      );
      if (targets.size === 0) return;

      this.pushHistory();
      this.tasks = this.tasks.filter((task) => !targets.has(task.id));
      // 清掉的可能正好是当前标签下唯一的那几条，避免筛选栏挂在空结果上
      this.clampActiveTag();
    },

    /**
     * 把 fromId 拖到 toId 的位置。
     *
     * 只允许在同一完成状态的组内移动：跨组拖动会同时改变 done，
     * 而用户拖动的意图是排序，不是顺手把任务标成完成。
     */
    moveTask(fromId: string, toId: string) {
      if (fromId === toId) return;

      const from = this.tasks.find((task) => task.id === fromId);
      const to = this.tasks.find((task) => task.id === toId);
      if (!from || !to || from.done !== to.done) return;

      const group = this.tasks
        .filter((task) => task.done === from.done)
        .sort(
          (a, b) =>
            b.order - a.order ||
            b.createdAt - a.createdAt ||
            a.id.localeCompare(b.id),
        );

      const fromIdx = group.findIndex((task) => task.id === fromId);
      const toIdx = group.findIndex((task) => task.id === toId);
      if (fromIdx < 0 || toIdx < 0) return;

      // 先摘下再插入。插入位置要在删除之后重算：from 在 to 前面时，
      // 删除会让 to 的索引前移一位，直接用原 toIdx 会落到错的位置。
      const [moved] = group.splice(fromIdx, 1);
      if (!moved) return;
      group.splice(fromIdx < toIdx ? toIdx - 1 : toIdx, 0, moved);

      // 重排整组而不是只改拖动项：相邻项 order 可能相同（旧数据），
      // 只改一个无法保证落点稳定。另一组不受影响，排序时先按 done 分组。
      const base = group.length;
      const orderById = new Map(group.map((task, index) => [task.id, base - index]));

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        orderById.has(task.id)
          ? { ...task, order: orderById.get(task.id) ?? task.order, updatedAt: ts }
          : task,
      );
    },

    /** 移到另一个列表 */
    moveToList(id: string, listId: number) {
      const current = this.tasks.find((task) => task.id === id);
      if (!current || current.listId === listId) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.id === id ? { ...task, listId, updatedAt: ts } : task,
      );
    },

    // ---------------------------------------------------------------- 列表操作

    addList(name: string) {
      const text = name.trim();
      if (!text) return;

      this.pushHistory();
      const id = this.nextListId();
      this.lists = [...this.lists, { id, name: text, createdAt: nowSecs() }];
      this.activeListId = id;
    },

    renameList(id: number, name: string) {
      const text = name.trim();
      const current = this.lists.find((list) => list.id === id);
      if (!current || !text || current.name === text) return;

      this.pushHistory();
      this.lists = this.lists.map((list) =>
        list.id === id ? { ...list, name: text } : list,
      );
    },

    /**
     * 删除列表。列表里的任务不会被删掉，而是退回默认清单——
     * 用户删的是分类，不是分类里的内容。
     */
    removeList(id: number) {
      if (!this.lists.some((list) => list.id === id)) return;

      this.pushHistory();
      const ts = nowSecs();
      this.tasks = this.tasks.map((task) =>
        task.listId === id ? { ...task, listId: DEFAULT_LIST_ID, updatedAt: ts } : task,
      );
      this.lists = this.lists.filter((list) => list.id !== id);

      if (this.activeListId === id) this.activeListId = ALL_LISTS_ID;
    },

    // ---------------------------------------------------------------- 视图状态

    setFilter(filter: Filter) {
      this.filter = filter;
    },

    setQuery(query: string) {
      this.query = query;
    },

    setActiveList(listId: number) {
      this.activeListId = listId;
    },

    clearNotice() {
      this.notice = null;
    },

    /**
     * 按标签筛选。点同一个标签再点一次即取消，符合「chips 是开关」的直觉。
     */
    toggleTag(tag: string) {
      const lowered = tag.toLowerCase();
      this.activeTag =
        this.activeTag && this.activeTag.toLowerCase() === lowered ? null : tag;
    },

    setTag(tag: string | null) {
      this.activeTag = tag;
    },

    /** 标签在全部任务里都消失了就撤掉筛选，别让界面卡在「没有匹配」上 */
    clampActiveTag() {
      if (!this.activeTag) return;
      const lowered = this.activeTag.toLowerCase();
      const alive = this.tasks.some((task) =>
        task.tags.some((tag) => tag.toLowerCase() === lowered),
      );
      if (!alive) this.activeTag = null;
    },

    // ---------------------------------------------------------------- 辅助

    /** 新任务落到哪个列表：在「全部」视图下就进默认清单 */
    targetListId(): number {
      return this.activeListId === ALL_LISTS_ID ? DEFAULT_LIST_ID : this.activeListId;
    },

    nextListId(): number {
      return this.lists.reduce((max, list) => Math.max(max, list.id), 0) + 1;
    },
  },
});
