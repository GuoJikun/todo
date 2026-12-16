import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { loadTasks } from "../api/tasks";
import type { Task, TaskList } from "../types";
import { ALL_LISTS_ID, DEFAULT_LIST_ID, TODAY_VIEW_ID } from "../constants";
import { useTodoStore } from "./todo";

vi.mock("../api/tasks", () => ({ loadTasks: vi.fn() }));

/** 固定「现在」，因为 store 里到处用 Date.now() 写 createdAt / updatedAt */
const NOW = new Date(2026, 11, 10, 9, 30, 0);
const NOW_SECS = Math.floor(NOW.getTime() / 1000);

const UUID_V4 = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

function makeTask(patch: Partial<Task> = {}): Task {
  return {
    id: "t1",
    title: "任务",
    done: false,
    completedAt: null,
    createdAt: 1_000,
    updatedAt: 1_000,
    remindAt: null,
    repeat: "once",
    priority: "normal",
    tags: [],
    dueAt: null,
    listId: DEFAULT_LIST_ID,
    order: 1,
    ...patch,
  };
}

const makeList = (id: number, name = `列表${id}`): TaskList => ({
  id,
  name,
  createdAt: 1_000,
});

beforeEach(() => {
  setActivePinia(createPinia());
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  vi.mocked(loadTasks).mockReset();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** 直接铺状态，跳过 load()，让每个用例只关心自己那一段逻辑 */
function seed(tasks: Task[] = [], lists: TaskList[] = []) {
  const store = useTodoStore();
  store.tasks = tasks;
  store.lists = lists;
  return store;
}

// ------------------------------------------------------------------ 新增

describe("add", () => {
  it("去掉首尾空白后入列，并压一次撤销栈", () => {
    const store = seed();

    store.add("  写周报  ");

    expect(store.tasks).toHaveLength(1);
    expect(store.tasks[0]).toMatchObject({
      title: "写周报",
      done: false,
      completedAt: null,
      createdAt: NOW_SECS,
      updatedAt: NOW_SECS,
      remindAt: null,
      repeat: "once",
      priority: "normal",
      tags: [],
      dueAt: null,
    });
    expect(store.canUndo).toBe(true);
  });

  it("只有空白时不新增，也不该留下一条空的历史", () => {
    const store = seed();

    store.add("   ");

    expect(store.tasks).toHaveLength(0);
    // 压了栈就会让用户按一次 Ctrl+Z 毫无反应，等于白按
    expect(store.canUndo).toBe(false);
  });

  it("新任务排在最前，order 比现有最大值大 1", () => {
    const store = seed([makeTask({ id: "a", order: 7 }), makeTask({ id: "b", order: 3 })]);

    store.add("新的");

    expect(store.tasks[0].title).toBe("新的");
    expect(store.tasks[0].order).toBe(8);
  });

  it("在「全部任务」视图下落到默认清单", () => {
    const store = seed();
    store.setActiveList(ALL_LISTS_ID);

    store.add("新的");

    expect(store.tasks[0].listId).toBe(DEFAULT_LIST_ID);
  });

  it("在具体列表视图下落到该列表", () => {
    const store = seed([], [makeList(2, "工作")]);
    store.setActiveList(2);

    store.add("新的");

    expect(store.tasks[0].listId).toBe(2);
  });

  it("id 是 v4 uuid，连续新增不会重复", () => {
    const store = seed();

    for (let i = 0; i < 120; i += 1) store.add(`任务 ${i}`);

    const ids = store.tasks.map((task) => task.id);
    for (const id of ids) expect(id).toMatch(UUID_V4);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("没有 randomUUID 时退回 getRandomValues，格式仍然是 v4", () => {
    // 非安全上下文里 crypto.randomUUID 不存在，这条降级路径必须自己
    // 把版本位和变体位设对，否则 uuid 的格式就废了
    vi.stubGlobal("crypto", {
      getRandomValues: (bytes: Uint8Array) => {
        for (let i = 0; i < bytes.length; i += 1) bytes[i] = i * 7;
        return bytes;
      },
    });
    const store = seed();

    store.add("任务");

    expect(store.tasks[0].id).toMatch(UUID_V4);
  });

  it("连 crypto 都没有时也能拿到合法的 id", () => {
    vi.stubGlobal("crypto", undefined);
    const store = seed();

    store.add("任务");

    expect(store.tasks[0].id).toMatch(UUID_V4);
  });
});

// ------------------------------------------------------------------ 完成

describe("toggle", () => {
  it("标记完成时写入 completedAt", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.toggle("a");

    expect(store.tasks[0]).toMatchObject({ done: true, completedAt: NOW_SECS });
  });

  it("取消完成时把 completedAt 清回 null", () => {
    // 留着旧的完成时刻，统计和以后按完成日归档都会算错
    const store = seed([makeTask({ id: "a", done: true, completedAt: 999 })]);

    store.toggle("a");

    expect(store.tasks[0]).toMatchObject({ done: false, completedAt: null });
  });

  it("id 不存在时什么都不做", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.toggle("不存在");

    expect(store.tasks[0].done).toBe(false);
    expect(store.canUndo).toBe(false);
  });
});

// ------------------------------------------------------------------ 删除

describe("remove", () => {
  it("删掉指定任务并压栈", () => {
    const store = seed([makeTask({ id: "a" }), makeTask({ id: "b" })]);

    store.remove("a");

    expect(store.tasks.map((task) => task.id)).toEqual(["b"]);
    expect(store.canUndo).toBe(true);
  });

  it("id 不存在时不压栈", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.remove("不存在");

    expect(store.tasks).toHaveLength(1);
    expect(store.canUndo).toBe(false);
  });

  it("删掉唯一带该标签的任务后，标签筛选自动取消", () => {
    // 否则界面卡在「没有匹配」，用户找不到原因
    const store = seed([makeTask({ id: "a", tags: ["工作"] })]);
    store.setTag("工作");

    store.remove("a");

    expect(store.activeTag).toBeNull();
  });
});

// ------------------------------------------------------------------ 其它字段

describe("rename", () => {
  it("保存去掉首尾空白后的标题", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.rename("a", "  新标题  ");

    expect(store.tasks[0].title).toBe("新标题");
  });

  it("空标题、未变化、id 不存在都不压栈", () => {
    const store = seed([makeTask({ id: "a", title: "原名" })]);

    store.rename("a", "   ");
    store.rename("a", "原名");
    store.rename("不存在", "新名");

    expect(store.tasks[0].title).toBe("原名");
    expect(store.canUndo).toBe(false);
  });
});

describe("setPriority", () => {
  it("改优先级", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.setPriority("a", "high");

    expect(store.tasks[0].priority).toBe("high");
  });

  it("设成同一个值时不压栈", () => {
    const store = seed([makeTask({ id: "a", priority: "high" })]);

    store.setPriority("a", "high");

    expect(store.canUndo).toBe(false);
  });
});

describe("setTags", () => {
  it("清理标签：去空白、剥 #、去重、限长、最多八个", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.setTags("a", [
      " 工作 ",
      "#工作", // 只差一个 # 和空白，算重复
      "#写作",
      "长".repeat(25), // 超过 24 字上限，整条丢弃
      "开发",
      "阅读",
      "健身",
      "旅行",
      "理财",
      "音乐",
      "电影", // 到第 8 个就截断，这条进不来
    ]);

    expect(store.tasks[0].tags).toEqual(["工作", "写作", "开发", "阅读", "健身", "旅行", "理财", "音乐"]);
  });

  it("清理后和原来一样时不压栈", () => {
    const store = seed([makeTask({ id: "a", tags: ["工作"] })]);

    store.setTags("a", [" 工作 "]);

    expect(store.canUndo).toBe(false);
  });

  it("移除当前视图下唯一正在筛选的标签后自动取消标签筛选", () => {
    const store = seed([makeTask({ id: "a", tags: ["工作", "写作"] })]);
    store.setTag("工作");

    store.setTags("a", ["写作"]);

    expect(store.activeTag).toBeNull();
  });
});

describe("setDue", () => {
  it("设截止日期与清除", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.setDue("a", 1_800_000_000);
    expect(store.tasks[0].dueAt).toBe(1_800_000_000);

    store.setDue("a", null);
    expect(store.tasks[0].dueAt).toBeNull();
  });

  it("值没变时不压栈", () => {
    const store = seed([makeTask({ id: "a", dueAt: 5 })]);

    store.setDue("a", 5);

    expect(store.canUndo).toBe(false);
  });
});

describe("setRemind", () => {
  it("清除提醒时重复方式一起归位为 once", () => {
    // 留一个「每天」在 null 上，数据含义就是脏的
    const store = seed([makeTask({ id: "a", remindAt: 1_700_000_000, repeat: "daily" })]);

    store.setRemind("a", null, "daily");

    expect(store.tasks[0].remindAt).toBeNull();
    expect(store.tasks[0].repeat).toBe("once");
  });

  it("时刻取整，并且不会落到 0 以下", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.setRemind("a", 1_700_000_000.6, "once");
    expect(store.tasks[0].remindAt).toBe(1_700_000_001);

    store.setRemind("a", -50, "once");
    expect(store.tasks[0].remindAt).toBe(1);
  });

  it("时刻与重复方式一起提交", () => {
    // 分两次写会出现「已改成每日、时刻还是上一个」的中间态，还会白落一次盘
    const store = seed([makeTask({ id: "a" })]);

    store.setRemind("a", 1_700_000_000, "daily");

    expect(store.tasks[0]).toMatchObject({ remindAt: 1_700_000_000, repeat: "daily" });
  });

  it("两个字段都没变时不压栈", () => {
    const store = seed([makeTask({ id: "a", remindAt: 1_700_000_000, repeat: "daily" })]);

    store.setRemind("a", 1_700_000_000, "daily");

    expect(store.canUndo).toBe(false);
  });
});

// ------------------------------------------------------------------ 批量

describe("clearCompleted", () => {
  it("只清当前列表里的已完成", () => {
    // 在「工作」里点清除，不该把「家里」的已完成一起抹掉
    const store = seed(
      [
        makeTask({ id: "a", done: true, completedAt: 1, listId: 1 }),
        makeTask({ id: "b", done: true, completedAt: 1, listId: 2 }),
        makeTask({ id: "c", listId: 1 }),
      ],
      [makeList(1), makeList(2)],
    );
    store.setActiveList(1);

    store.clearCompleted();

    expect(store.tasks.map((task) => task.id)).toEqual(["b", "c"]);
  });

  it("在「全部任务」下清掉所有已完成", () => {
    const store = seed([
      makeTask({ id: "a", done: true, completedAt: 1, listId: 1 }),
      makeTask({ id: "b", done: true, completedAt: 1, listId: 2 }),
      makeTask({ id: "c" }),
    ]);

    store.clearCompleted();

    expect(store.tasks.map((task) => task.id)).toEqual(["c"]);
  });

  it("没有已完成时不压栈", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.clearCompleted();

    expect(store.canUndo).toBe(false);
  });

  it("清完之后当前标签没人用了就取消筛选", () => {
    const store = seed([makeTask({ id: "a", done: true, completedAt: 1, tags: ["工作"] })]);
    store.setTag("工作");

    store.clearCompleted();

    expect(store.activeTag).toBeNull();
  });
});

// ------------------------------------------------------------------ 排序与移动

describe("moveTask", () => {
  it("拖到某行上方就插在它前面，整组 order 重排为连续值", () => {
    const store = seed([
      makeTask({ id: "a", order: 1, createdAt: 100 }),
      makeTask({ id: "b", order: 2, createdAt: 200 }),
      makeTask({ id: "c", order: 3, createdAt: 300 }),
    ]);

    store.moveTask("a", "c");

    expect(store.visible.map((task) => task.id)).toEqual(["a", "c", "b"]);
    const orderById = new Map(store.tasks.map((task) => [task.id, task.order]));
    expect([...orderById.values()].sort()).toEqual([1, 2, 3]);
  });

  it("从上往下拖时顶替目标行的位置，而不是停在它前面", () => {
    const store = seed([
      makeTask({ id: "a", order: 3, createdAt: 100 }),
      makeTask({ id: "b", order: 2, createdAt: 200 }),
      makeTask({ id: "c", order: 1, createdAt: 300 }),
    ]);

    store.moveTask("a", "b");

    expect(store.visible.map((task) => task.id)).toEqual(["b", "a", "c"]);
    const orderById = new Map(store.tasks.map((task) => [task.id, task.order]));
    expect(orderById.get("b")).toBeGreaterThan(orderById.get("a") ?? 0);
    expect(orderById.get("a")).toBeGreaterThan(orderById.get("c") ?? 0);
  });

  it("拖到最后一行能真的落到末尾", () => {
    const store = seed([
      makeTask({ id: "a", order: 3, createdAt: 100 }),
      makeTask({ id: "b", order: 2, createdAt: 200 }),
      makeTask({ id: "c", order: 1, createdAt: 300 }),
    ]);

    store.moveTask("a", "c");

    expect(store.visible.map((task) => task.id)).toEqual(["b", "c", "a"]);
  });

  it("「今天」视图里跨紧迫度分组拖动不改变任何东西", () => {
    const at = (day: number) => Math.floor(new Date(2026, 11, day, 12, 0, 0).getTime() / 1000);
    const store = seed([
      makeTask({ id: "overdue", dueAt: at(9), order: 3 }),
      makeTask({ id: "remind", remindAt: at(10), order: 2 }),
    ]);
    store.setActiveList(TODAY_VIEW_ID);

    expect(store.visible.map((task) => task.id)).toEqual(["overdue", "remind"]);

    store.moveTask("remind", "overdue");

    expect(store.visible.map((task) => task.id)).toEqual(["overdue", "remind"]);
    expect(store.canUndo).toBe(false);
  });

  it("跨完成状态不移动——拖动的意图是排序，不是顺手标记完成", () => {
    const store = seed([makeTask({ id: "a", order: 1 }), makeTask({ id: "b", order: 2, done: true })]);

    store.moveTask("a", "b");

    expect(store.tasks.find((task) => task.id === "a")?.order).toBe(1);
    expect(store.canUndo).toBe(false);
  });

  it("拖到自己身上、或 id 不存在时什么都不做", () => {
    const store = seed([makeTask({ id: "a", order: 1 })]);

    store.moveTask("a", "a");
    store.moveTask("a", "不存在");

    expect(store.canUndo).toBe(false);
  });

  it("另一组的 order 不受影响", () => {
    const store = seed([
      makeTask({ id: "a", order: 1 }),
      makeTask({ id: "b", order: 2 }),
      makeTask({ id: "z", order: 99, done: true, completedAt: 1 }),
    ]);

    store.moveTask("a", "b");

    expect(store.tasks.find((task) => task.id === "z")?.order).toBe(99);
  });
});

describe("moveToList", () => {
  it("换列表，且不用动 order", () => {
    const store = seed([makeTask({ id: "a", listId: DEFAULT_LIST_ID, order: 5 })]);

    store.moveToList("a", 2);

    expect(store.tasks[0]).toMatchObject({ listId: 2, order: 5 });
  });

  it("已经在目标列表时不压栈", () => {
    const store = seed([makeTask({ id: "a", listId: 2 })]);

    store.moveToList("a", 2);

    expect(store.canUndo).toBe(false);
  });
});

// ------------------------------------------------------------------ 列表

describe("列表", () => {
  it("新建列表会生成递增 id 并切过去", () => {
    const store = seed([], [makeList(1), makeList(4)]);

    store.addList("  读书  ");

    expect(store.lists[store.lists.length - 1]).toMatchObject({ id: 5, name: "读书" });
    expect(store.activeListId).toBe(5);
  });

  it("空名字不建列表", () => {
    const store = seed();

    store.addList("  ");

    expect(store.lists).toHaveLength(0);
    expect(store.canUndo).toBe(false);
  });

  it("删列表时任务退回默认清单——用户删的是分类，不是内容", () => {
    const store = seed(
      [makeTask({ id: "a", listId: 1 }), makeTask({ id: "b", listId: 2 })],
      [makeList(1), makeList(2)],
    );

    store.removeList(1);

    expect(store.tasks.find((task) => task.id === "a")?.listId).toBe(DEFAULT_LIST_ID);
    expect(store.lists.map((list) => list.id)).toEqual([2]);
  });

  it("删掉的正好是当前列表时回落到全部任务", () => {
    const store = seed([], [makeList(1)]);
    store.setActiveList(1);

    store.removeList(1);

    expect(store.activeListId).toBe(ALL_LISTS_ID);
  });

  it("重命名列表", () => {
    const store = seed([], [makeList(1, "旧名")]);

    store.renameList(1, "  新名  ");

    expect(store.lists[0].name).toBe("新名");
  });
});

// ------------------------------------------------------------------ 撤销重做

describe("撤销与重做", () => {
  it("撤销回到上一步，重做再还原", () => {
    const store = seed();
    store.add("甲");
    store.add("乙");

    store.undo();
    expect(store.tasks.map((task) => task.title)).toEqual(["甲"]);

    store.redo();
    expect(store.tasks.map((task) => task.title)).toEqual(["乙", "甲"]);
  });

  it("撤销后又做了新操作，重做栈作废", () => {
    const store = seed();
    store.add("甲");
    store.undo();

    store.add("丙");

    expect(store.canRedo).toBe(false);
  });

  it("撤销栈上限 50，最老的一步被挤掉", () => {
    const store = seed();

    for (let i = 0; i < 60; i += 1) store.add(`任务 ${i}`);

    expect(store.past).toHaveLength(50);
  });

  it("撤销掉「新建列表」后，当前列表回落到全部任务", () => {
    // 否则 activeListId 指向一个不存在的列表，界面空白且侧边栏没有任何高亮
    const store = seed();
    store.addList("工作");
    expect(store.activeListId).toBe(1);

    store.undo();

    expect(store.activeListId).toBe(ALL_LISTS_ID);
  });

  it("撤销把任务带回来了，但不会把已取消的标签筛选一起复活", () => {
    // 删掉最后一条带该标签的任务时筛选就取消了；撤销只回滚数据，
    // 视图状态不进快照——否则用户按一次撤销，视线会跟着跳一次位置
    const store = seed([makeTask({ id: "a", tags: ["工作"] })]);
    store.setTag("工作");
    store.remove("a");
    expect(store.activeTag).toBeNull();

    store.undo();

    expect(store.activeTag).toBeNull();
    expect(store.tasks).toHaveLength(1);
  });

  it("空栈时撤销重做都是安全的空操作", () => {
    const store = seed([makeTask({ id: "a" })]);

    store.undo();
    store.redo();

    expect(store.tasks).toHaveLength(1);
  });
});

// ------------------------------------------------------------------ getters

describe("counts", () => {
  it("只统计当前列表，且不受搜索条件影响", () => {
    const store = seed(
      [
        makeTask({ id: "a", listId: 1 }),
        makeTask({ id: "b", listId: 1, done: true, completedAt: 1 }),
        makeTask({ id: "c", listId: 2 }),
      ],
      [makeList(1), makeList(2)],
    );
    store.setActiveList(1);
    store.setQuery("完全不匹配");

    expect(store.counts).toEqual({ all: 2, active: 1, done: 1 });
  });
});

describe("visible", () => {
  const base = () => [
    makeTask({ id: "a", title: "写周报", order: 3, tags: ["工作"] }),
    makeTask({ id: "b", title: "买菜", order: 2, tags: ["生活"] }),
    makeTask({ id: "c", title: "跑通构建", order: 1, done: true, completedAt: 1, tags: ["开发"] }),
  ];

  it("未完成在前，组内按 order 降序", () => {
    const store = seed(base());

    expect(store.visible.map((task) => task.id)).toEqual(["a", "b", "c"]);
  });

  it("三态过滤", () => {
    const store = seed(base());

    store.setFilter("active");
    expect(store.visible.map((task) => task.id)).toEqual(["a", "b"]);

    store.setFilter("done");
    expect(store.visible.map((task) => task.id)).toEqual(["c"]);
  });

  it("搜索匹配标题，也匹配标签", () => {
    const store = seed(base());

    store.setQuery("周报");
    expect(store.visible.map((task) => task.id)).toEqual(["a"]);

    store.setQuery("生活");
    expect(store.visible.map((task) => task.id)).toEqual(["b"]);
  });

  it("标签筛选大小写不敏感", () => {
    const store = seed([makeTask({ id: "a", tags: ["Work"] })]);

    store.setTag("work");

    expect(store.visible).toHaveLength(1);
  });

  it("过滤与搜索叠加时取交集", () => {
    const store = seed(base());

    store.setFilter("active");
    store.setQuery("跑通");

    expect(store.visible).toHaveLength(0);
  });

  it("排序不会改写 state.tasks 的顺序", () => {
    // 交出去的是原数组就会让排序就地改状态，也会让持久化插件误判变更
    const store = seed(base());
    const before = store.tasks.map((task) => task.id);

    store.visible;

    expect(store.tasks.map((task) => task.id)).toEqual(before);
  });
});

describe("allTags", () => {
  it("只看当前列表，大小写不同的算同一个标签", () => {
    const store = seed(
      [
        makeTask({ id: "a", tags: ["工作", "Work"], listId: 1 }),
        makeTask({ id: "b", tags: ["work", "生活"], listId: 1 }),
        makeTask({ id: "c", tags: ["别的"], listId: 2 }),
      ],
      [makeList(1), makeList(2)],
    );
    store.setActiveList(1);

    // 排序结果依赖 collation，别把具体顺序写死；去重才是这里要守的东西
    expect(store.allTags.map((tag) => tag.toLowerCase()).sort()).toEqual(
      ["work", "工作", "生活"].sort(),
    );
  });
});

describe("toggleTag", () => {
  it("点同一个标签再点一次就取消", () => {
    const store = seed();

    store.toggleTag("工作");
    expect(store.activeTag).toBe("工作");

    store.toggleTag("工作");
    expect(store.activeTag).toBeNull();
  });

  it("点另一个标签直接换过去", () => {
    const store = seed();

    store.toggleTag("工作");
    store.toggleTag("生活");

    expect(store.activeTag).toBe("生活");
  });

  it("切换到不含当前筛选标签的清单时自动清除筛选，含有时保留", () => {
    const store = seed(
      [
        makeTask({ id: "a", listId: 1, tags: ["工作"] }),
        makeTask({ id: "b", listId: 2, tags: ["工作"] }),
        makeTask({ id: "c", listId: 3, tags: ["生活"] }),
      ],
      [makeList(1), makeList(2), makeList(3)],
    );
    store.setActiveList(1);
    store.setTag("工作");

    store.setActiveList(2);
    expect(store.activeTag).toBe("工作");

    store.setActiveList(3);
    expect(store.activeTag).toBeNull();
  });

  it("把当前清单里唯一带该标签的任务移走后自动清除筛选", () => {
    const store = seed(
      [makeTask({ id: "a", listId: 1, tags: ["工作"] })],
      [makeList(1), makeList(2)],
    );
    store.setActiveList(1);
    store.setTag("工作");

    store.moveToList("a", 2);

    expect(store.activeTag).toBeNull();
  });
});

// ------------------------------------------------------------------ 今天视图

describe("今天视图", () => {
  /** 本地时区 2026-12-xx 的某个时刻，Unix 秒 */
  const at = (day: number, hour = 0, minute = 0) =>
    Math.floor(new Date(2026, 11, day, hour, minute, 0).getTime() / 1000);

  it("收录今天与逾期的截止日、今天与逾期的单次提醒、每日提醒和今天完成的任务", () => {
    const store = seed(
      [
        makeTask({ id: "dueToday", dueAt: at(10) }),
        makeTask({ id: "dueYesterday", dueAt: at(9) }),
        makeTask({ id: "dueTomorrow", dueAt: at(11) }),
        makeTask({ id: "onceToday", remindAt: at(10, 15) }),
        makeTask({ id: "onceOverdue", remindAt: at(9, 15) }),
        makeTask({ id: "onceTomorrow", remindAt: at(11, 10) }),
        makeTask({ id: "daily", remindAt: at(9, 8, 30), repeat: "daily" }),
        makeTask({ id: "plain", createdAt: NOW_SECS }),
        makeTask({ id: "doneToday", done: true, completedAt: NOW_SECS, listId: 2 }),
        makeTask({ id: "doneYesterday", done: true, completedAt: at(9, 12), dueAt: at(9) }),
      ],
      [makeList(2)],
    );
    store.setActiveList(TODAY_VIEW_ID);

    expect(store.visible.map((task) => task.id).sort()).toEqual(
      ["daily", "doneToday", "dueToday", "dueYesterday", "onceOverdue", "onceToday"].sort(),
    );
    expect(store.todayPending).toBe(5);
    expect(store.counts).toEqual({ all: 6, active: 5, done: 1 });
  });

  it("按紧迫度排序：逾期截止 → 今天截止 → 提醒时刻，已完成垫底", () => {
    const store = seed([
      makeTask({ id: "done", done: true, completedAt: NOW_SECS }),
      makeTask({ id: "r21", remindAt: at(10, 21) }),
      makeTask({ id: "daily8", remindAt: at(9, 8, 30), repeat: "daily" }),
      makeTask({ id: "dueToday", dueAt: at(10), order: 1 }),
      makeTask({ id: "overdue1", dueAt: at(9) }),
      makeTask({ id: "overdue2", dueAt: at(8) }),
    ]);
    store.setActiveList(TODAY_VIEW_ID);

    expect(store.visible.map((task) => task.id)).toEqual([
      "overdue2",
      "overdue1",
      "dueToday",
      "daily8",
      "r21",
      "done",
    ]);
  });

  it("在「今天」视图下新建任务落到默认清单", () => {
    const store = seed([], [makeList(1)]);
    store.setActiveList(TODAY_VIEW_ID);

    store.add("新的");

    expect(store.tasks[0].listId).toBe(DEFAULT_LIST_ID);
  });

  it("撤销重做不会把视图踢回全部任务", () => {
    const store = seed([], [makeList(1)]);
    store.setActiveList(TODAY_VIEW_ID);
    store.add("甲");

    store.undo();

    expect(store.activeListId).toBe(TODAY_VIEW_ID);
  });

  it("在「今天」下清除已完成只清今天完成的任务", () => {
    const store = seed(
      [
        makeTask({ id: "today", done: true, completedAt: NOW_SECS, listId: 1 }),
        makeTask({ id: "yesterday", done: true, completedAt: at(9, 12), listId: 1 }),
        makeTask({ id: "undone", dueAt: at(10), listId: 2 }),
      ],
      [makeList(1), makeList(2)],
    );
    store.setActiveList(TODAY_VIEW_ID);

    store.clearCompleted();

    expect(store.tasks.map((task) => task.id).sort()).toEqual(["undone", "yesterday"]);
  });

  it("跨午夜刷新日期边界后，今天视图随之变化", () => {
    const store = seed([
      makeTask({ id: "doneToday", done: true, completedAt: NOW_SECS }),
      makeTask({ id: "dueTomorrow", dueAt: at(11) }),
    ]);
    store.setActiveList(TODAY_VIEW_ID);
    expect(store.visible.map((task) => task.id)).toEqual(["doneToday"]);

    vi.setSystemTime(new Date(2026, 11, 11, 0, 5, 0));
    store.refreshDay();

    expect(store.visible.map((task) => task.id)).toEqual(["dueTomorrow"]);
    expect(store.todayPending).toBe(1);
  });
});

// ------------------------------------------------------------------ 与持久化插件的约定

describe("与持久化插件的约定", () => {
  it("改动数据的 action 一律换掉 tasks 的数组引用", () => {
    // 插件靠引用比较判断要不要写盘，就地修改会让它看不见变化、静默丢数据
    const store = seed([makeTask({ id: "x" })]);
    const actions: Array<[string, () => void]> = [
      ["add", () => store.add("新")],
      ["toggle", () => store.toggle("x")],
      ["rename", () => store.rename("x", "改名")],
      ["setPriority", () => store.setPriority("x", "high")],
      ["setTags", () => store.setTags("x", ["a"])],
      ["setDue", () => store.setDue("x", 123)],
      ["setRemind", () => store.setRemind("x", 456, "once")],
    ];

    for (const [name, act] of actions) {
      const before = store.tasks;
      act();
      expect(store.tasks, `${name} 应当整体替换数组`).not.toBe(before);
    }
  });

  it("改列表时换掉 lists 的数组引用", () => {
    const store = seed([], [makeList(1)]);

    const before = store.lists;
    store.addList("工作");

    expect(store.lists).not.toBe(before);
  });
});

// ------------------------------------------------------------------ 加载

describe("load", () => {
  it("读到的数据落进 state，视图落在全部任务", async () => {
    vi.mocked(loadTasks).mockResolvedValue({
      tasks: [makeTask({ id: "r" })],
      lists: [makeList(1)],
      notice: "有一个损坏的文件已改名",
    });
    const store = useTodoStore();
    store.setActiveList(1);

    await store.load();

    expect(store.tasks.map((task) => task.id)).toEqual(["r"]);
    expect(store.notice).toBe("有一个损坏的文件已改名");
    // 按列表落点会让用户以为默认清单里的任务丢了
    expect(store.activeListId).toBe(ALL_LISTS_ID);
    expect(store.hydrated).toBe(true);
    expect(store.loading).toBe(false);
    expect(store.error).toBeNull();
  });

  it("读失败时给出错误文案，但仍然放开写入", async () => {
    // 不放开的话用户后续的每一次操作都不落盘，等于静默丢数据
    vi.mocked(loadTasks).mockRejectedValue(new Error("磁盘没了"));
    const store = useTodoStore();

    await store.load();

    expect(store.error).toBe("读取任务失败：磁盘没了");
    expect(store.hydrated).toBe(true);
    expect(store.loading).toBe(false);
  });
});
