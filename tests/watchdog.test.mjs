import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const template = readFileSync(new URL("../src-tauri/src/cdp.rs", import.meta.url), "utf8");

function injectedFunction(name) {
  const match = new RegExp(`^  (?:async )?function ${name}\\([\\s\\S]*?^  \\}\\}\\r?$`, "m").exec(template);
  assert.ok(match, `missing injected function ${name}`);
  return match[0].replaceAll("{{", "{").replaceAll("}}", "}");
}

function watchdogHostFixture() {
  const method = (name) => {
    const match = new RegExp(`^    ${name}: [\\s\\S]*?^    \\}\\},`, "m").exec(template);
    assert.ok(match, `missing watchdog API method ${name}`);
    return match[0];
  };
  const loop = /^  const timer = setInterval\([\s\S]*?^  \}\}, 1000\);/m.exec(template);
  assert.ok(loop, "missing watchdog loop");
  const functions = [
    "isHostBridgeOnline", "revokeWatchdogHost", "isWatchdogActive", "claimToolkitOwner",
    "isToolkitOwner", "canExecuteRecovery", "clearCountdownTimer", "cancelCountdown", "startCountdown",
  ].map(injectedFunction).join("\n");
  const fakeClock = { now: 100_000 };
  const intervals = new Map();
  let nextTimer = 0;
  let recoveries = 0;
  const cfg = { watchdogEnabled: true, watchdogCountdownSec: 1, configVersion: 1 };
  const state = { cfg, lastConfigVersion: cfg.configVersion, lastRemoteWatchdogEnabled: true, recoveryToken: 0, lastUrl: "/" };
  const window = {};
  const host = runInNewContext(`
    const OWNER_KEY = 'owner', KEY = 'watchdog', INSTANCE_ID = 'test', WATCHDOG_VER = 'test';
    const HOST_BRIDGE_OFFLINE_MS = 18_000;
    let lastHostBridgeAt = Date.now(), lastThoughtBridgeAt = Date.now(), lastMetricsSyncAt = Date.now();
    let pinnedOpen = false, hoverOpen = false;
    const verifyRecoveryTarget = (_target, token) => canExecuteRecovery(token);
    ${functions}
    ${loop[0].replaceAll("{{", "{").replaceAll("}}", "}")}
    const api = {${method("updateConfig")}${method("markHostOffline")}};
    window[KEY] = api;
    claimToolkitOwner();
    ({ api, canExecuteRecovery, startCountdown, timer });
  `.replaceAll("{{", "{").replaceAll("}}", "}"), {
    state, window, Date: { now: () => fakeClock.now }, location: { href: "/" },
    setInterval: (fn) => { intervals.set(++nextTimer, fn); return nextTimer; },
    clearInterval: (id) => intervals.delete(id),
    suppressOtherWatchdogs() {}, renderHud() {}, syncPopoverState() {}, syncQuickPhrases() {},
    getOrCreateConvState: () => ({}), getCurrentConvId: () => "source", getCancelBtn: () => null,
    applyLocalization() {}, scanThoughtPanels() {}, findRetryBtn: () => null,
    doRecover: () => { recoveries++; },
  });
  return { ...host, state, window, cfg, fakeClock, intervals, recoveries: () => recoveries };
}

test("markHostOffline releases ownership and immediately cancels the current recovery countdown", () => {
  const t = watchdogHostFixture();
  t.startCountdown("retry-btn", { convId: "source" });
  const token = t.state.recoveryToken;
  const timer = t.state.countdownTimer;
  const pendingTick = t.intervals.get(timer);
  assert.equal(t.canExecuteRecovery(token), true);
  t.api.markHostOffline();
  assert.equal(t.canExecuteRecovery(), false);
  assert.ok(t.state.recoveryToken > token);
  assert.equal(t.state.countdownLeft, 0);
  assert.equal(t.intervals.has(timer), false);
  assert.equal(t.window.owner, undefined);
  t.intervals.get(t.timer)();
  assert.equal(t.window.owner, undefined);
  pendingTick();
  assert.equal(t.recoveries(), 0);
});

test("an expired heartbeat stops recovery and updateConfig resumes it with a fresh token", () => {
  const t = watchdogHostFixture();
  t.startCountdown("retry-btn", { convId: "source" });
  const oldToken = t.state.recoveryToken;
  t.fakeClock.now += 18_000;
  assert.equal(t.canExecuteRecovery(oldToken), false);
  t.intervals.get(t.timer)();
  assert.equal(t.window.owner, undefined);
  assert.equal(t.state.countdownLeft, 0);
  t.api.updateConfig(t.cfg);
  assert.equal(t.canExecuteRecovery(), true);
  assert.equal(t.canExecuteRecovery(oldToken), false);
  t.startCountdown("retry-btn", { convId: "source" });
  t.intervals.get(t.state.countdownTimer)();
  assert.equal(t.recoveries(), 1);

  // 浏览器节流期间主循环可能没有机会清理过期倒计时。
  t.startCountdown("retry-btn", { convId: "source" });
  const missedToken = t.state.recoveryToken;
  t.fakeClock.now += 18_000;
  t.api.updateConfig(t.cfg);
  assert.equal(t.state.countdownLeft, 0);
  assert.equal(t.canExecuteRecovery(), true);
  assert.equal(t.canExecuteRecovery(missedToken), false);
});

test("a newer disable invalidates recovery and rejects a stale enable", () => {
  const t = watchdogHostFixture();
  t.startCountdown("retry-btn", { convId: "source" });
  const token = t.state.recoveryToken;
  const timer = t.state.countdownTimer;
  const pendingTick = t.intervals.get(timer);
  t.api.updateConfig({ ...t.cfg, watchdogEnabled: false, configVersion: 2 });

  assert.ok(t.state.recoveryToken > token);
  assert.equal(t.intervals.has(timer), false);
  assert.equal(t.state.lastConfigVersion, 2);
  assert.equal(t.api.updateConfig(t.cfg), false);
  assert.equal(t.state.cfg.watchdogEnabled, false);
  pendingTick();
  assert.equal(t.recoveries(), 0);
  assert.equal(t.canExecuteRecovery(token), false);

  t.api.updateConfig({ ...t.cfg, configVersion: 3 });
  assert.equal(t.canExecuteRecovery(), true);
  assert.equal(t.canExecuteRecovery(token), false);
});

test("the HUD ignores metrics for a different conversation during navigation", () => {
  const location = { pathname: "/c/conversation-a" };
  const first = { conversationId: "conversation-a", ctxPct: 75 };
  const second = { conversationId: "conversation-b", ctxPct: 20 };
  const state = { metrics: first };
  const getCurrentMetrics = runInNewContext(
    `${injectedFunction("getCurrentConvId")}\n${injectedFunction("getCurrentMetrics")}\ngetCurrentMetrics`,
    { location, state },
  );

  assert.equal(getCurrentMetrics(), first);
  location.pathname = "/c/conversation-b";
  assert.equal(getCurrentMetrics(), null);
  state.metrics = second;
  assert.equal(getCurrentMetrics(), second);
  location.pathname = "/";
  assert.equal(getCurrentMetrics(), null);
  location.pathname = "/c/conversation-a";
  assert.equal(getCurrentMetrics(), null);
});

test("a persistent stop button consumes one retry per timeout and trips the circuit breaker", async () => {
  const conversation = { taskRetryCount: 0, circuitBroken: false };
  const state = { cfg: { watchdogMaxRetriesPerTask: 2 }, recovering: false };
  let now = 1000;
  let clicks = 0;
  const button = { click: () => { clicks++; } };
  const recover = runInNewContext(`${injectedFunction("resetConvIdleTimer")}\n${injectedFunction("doRecover")}\ndoRecover`, {
    state,
    Date: class extends Date { static now() { return now; } },
    setTimeout: (callback, delay) => { now += delay; callback(); },
    verifyRecoveryTarget: () => true,
    getOrCreateConvState: () => conversation,
    getCancelBtn: () => button,
    getChatSig: () => "stable",
    sendTextToComposer: () => assert.fail("the conversation never stopped"),
    renderHud() {},
  });
  const target = { convId: "conv-test" };

  await recover("stall", 1, target);
  assert.equal(conversation.taskRetryCount, 1);
  assert.equal(conversation.circuitBroken, false);
  assert.equal(clicks, 2);

  await recover("stall", 2, target);
  assert.equal(conversation.taskRetryCount, 2);
  assert.equal(conversation.circuitBroken, true);
  assert.equal(conversation.timerResetSeq, 2);
  assert.equal(conversation.lastChangeAt, now);
  assert.equal(clicks, 4);

  await recover("stall", 3, target);
  assert.equal(conversation.taskRetryCount, 2);
  assert.equal(clicks, 4);
});

test("the current turn reports an earlier parallel badge and an explicit stop independently", () => {
  const geometry = () => ({ width: 24, height: 16, left: 250 });
  const element = (textContent) => ({ textContent, children: [], offsetParent: {}, getBoundingClientRect: geometry });
  const badges = [element("Running"), element("Done")];
  const stops = [];
  const currentTurn = { querySelectorAll: () => badges };
  const main = {
    getBoundingClientRect: geometry,
    querySelectorAll: (selector) => {
      if (selector === 'button[aria-label="Stop execution"]') return stops;
      assert.equal(selector, '[data-testid="agent-response"]');
      return [currentTurn];
    },
  };
  const activity = runInNewContext(`${injectedFunction("getToolActivity")}\ngetToolActivity`, {
    getMainContainer: () => main,
    getCurConvState: () => ({ turnProgress: { latestStepStatus: 3 } }),
    getNodeRawOriginalText: (el) => el.textContent,
    getComputedStyle: () => ({ visibility: "visible" }),
    isInsideComposerOrDock: () => false,
  });

  let report = activity();
  assert.equal(report.toolRunningBadge, true);
  assert.equal(report.toolStopVisible, false);
  badges[0].textContent = "Done";
  stops.push(element(""));
  report = activity();
  assert.equal(report.toolRunningBadge, false);
  assert.equal(report.toolStopVisible, true);
});

const handoffScript = readFileSync(new URL("../src-tauri/src/watchdog_handoff.js", import.meta.url), "utf8");

test("automatic continue rechecks the draft, editor, target and send button before clicking", async () => {
  for (const scenario of ["ok", "failed insert", "changed draft", "replaced editor", "disabled", "switched"]) {
    let clicks = 0;
    let now = 0;
    let valid = true;
    const button = { disabled: scenario === "disabled", click: () => clicks++ };
    let editor = {innerText: "", getClientRects: () => [1], closest: () => ({querySelector: () => button})};
    const send = runInNewContext(handoffScript + "\nsendWatchdogText", {
      document: { querySelectorAll: () => [editor] },
      Date: { now: () => now }, getCancelBtn: () => null,
      insertComposerText: (ed, text) => {
        if (scenario === "failed insert") return false;
        ed.innerText = text;
        return true;
      },
      setTimeout(fn, delay) {
        now += delay;
        if (scenario === "changed draft") editor.innerText += " 我还在编辑";
        if (scenario === "replaced editor") editor = {...editor};
        if (scenario === "switched") valid = false;
        fn();
      },
    });
    const result = send("继续", () => valid);
    if (scenario === "ok") await result;
    else await assert.rejects(result, undefined, scenario);
    assert.equal(clicks, scenario === "ok" ? 1 : 0, scenario);
  }
});

test("retry is scoped to this conversation's current error card", () => {
  const view = { querySelectorAll: () => cards };
  const button = { offsetParent: {}, disabled: false, innerText: "重试" };
  function card(body, turn, owner = view) {
    return {
      closest: sel => sel === "[data-turn-content]" ? turn : owner,
      querySelectorAll: () => [button],
      cloneNode: () => ({textContent: body, querySelectorAll: () => []}),
    };
  }
  let cards = [card("网络错误", {dataset:{turnContent:"older"}}), card("错误", null, {}), card("", null)];
  const find = runInNewContext(injectedFunction("findRetryBtn") + "\nfindRetryBtn", {
    watchdogEditor: () => ({closest: () => view}),
  });
  assert.equal(find(), null);
  cards.push(card("智能体因错误而终止", null));
  assert.equal(find(), button);
});

test("automatic continue sends chunked-edit guidance prompt and increments retry count", async () => {
  const cs = {taskRetryCount: 0, lastBackendTurnIdx: 12};
  const state = {cfg: {watchdogMaxRetriesPerTask: 3}};
  const sent = [];
  const recover = runInNewContext(injectedFunction("doRecover") + "\ndoRecover", {
    state, verifyRecoveryTarget: () => true, getOrCreateConvState: () => cs,
    getCancelBtn: () => null, setTimeout: callback => callback(),
    sendWatchdogText: async (text) => { sent.push(text); },
    resetConvIdleTimer() {}, renderHud() {}, getChatSig: () => "",
  });
  await recover("stall", 1, {convId: "source", turnUserIdx: 12});
  assert.deepEqual(sent, ["继续（若刚才在生成超大文件导致长时间无响应，请改为小步 edit_file 分块修改）"]);
  assert.equal(cs.taskRetryCount, 1);
  assert.equal(cs.expectAutoTurnFromIdx, 12);
});

test("a rejected automatic continue does not consume a retry or claim success", async () => {
  const cs = {taskRetryCount: 0};
  const state = {cfg: {watchdogMaxRetriesPerTask: 1}};
  const recover = runInNewContext(injectedFunction("doRecover") + "\ndoRecover", {
    state, verifyRecoveryTarget: () => true, getOrCreateConvState: () => cs,
    getCancelBtn: () => null, setTimeout: callback => callback(),
    sendWatchdogText: async () => { throw Error("输入框内容已变化"); },
    resetConvIdleTimer() {}, renderHud() {}, getChatSig: () => "",
  });
  await recover("stall", 1, {convId: "source"});
  assert.equal(cs.taskRetryCount, 0);
  assert.equal(Boolean(cs.circuitBroken), false);
  assert.match(state.lastEvent, /未发送/);
});

test("metrics capsule stays hidden when empty or when toolkit host goes offline", () => {
  const makeEl = () => ({
    style: {},
    attrs: new Map(),
    textContent: "",
    setAttribute(k, v) {
      this.attrs.set(k, String(v));
    },
  });
  const dock = makeEl();
  const metricsPill = makeEl();
  const metricsEmpty = makeEl();
  const metricsWdDot = makeEl();
  const wdPill = makeEl();
  const sbAlertPill = makeEl();
  const sbAlertBanner = makeEl();
  const tpsChip = makeEl();
  const tpsText = makeEl();
  const cacheChip = makeEl();
  const cacheText = makeEl();
  const ctxChip = makeEl();
  const ctxText = makeEl();
  const ringArc = makeEl();
  const sep1 = makeEl();
  const sep2 = makeEl();

  let now = 100_000;
  let popoverSyncCalls = 0;
  let currentMetrics = { tps: 72, cacheHitPct: 88, ctxPct: 35 };
  const ctx = {
    METRICS_HOST_OFFLINE_MS: 12000,
    lastMetricsSyncAt: now,
    RING_C: 44,
    state: { cfg: { showMetricsBar: true, watchdogEnabled: false } },
    hoverOpen: true,
    pinnedOpen: true,
    dock,
    metricsPill,
    metricsEmpty,
    metricsWdDot,
    wdPill,
    sbAlertPill,
    sbAlertBanner,
    tpsChip,
    tpsText,
    cacheChip,
    cacheText,
    ctxChip,
    ctxText,
    ringArc,
    sep1,
    sep2,
    Date: class extends Date {
      static now() {
        return now;
      }
    },
    ensureDockMounted: () => true,
    getCurrentMetrics: () => currentMetrics,
    syncPopoverState: () => {
      popoverSyncCalls++;
    },
    renderPopover() {},
    positionPopover() {},
  };

  const renderHud = runInNewContext(
    `${injectedFunction("isMetricsHostOnline")}\n${injectedFunction("renderHud")}\nrenderHud`,
    ctx
  );

  // 1. 工具箱在线且有真实用量 -> 正常显示胶囊，隐藏「暂无用量数据」
  renderHud();
  assert.equal(metricsPill.style.display, "inline-flex");
  assert.equal(metricsEmpty.style.display, "none");
  assert.equal(dock.style.display, "inline-flex");
  assert.equal(dock.attrs.get("data-agyt-host-online"), "1");

  // 2. 当前会话暂无用量数据 -> 直接隐藏胶囊与底栏，不显示「暂无用量数据」
  currentMetrics = null;
  renderHud();
  assert.equal(metricsPill.style.display, "none");
  assert.equal(metricsEmpty.style.display, "none");
  assert.equal(dock.style.display, "none");
  assert.equal(ctx.hoverOpen, false);
  assert.equal(ctx.pinnedOpen, false);
  assert.ok(popoverSyncCalls >= 1);

  // 3. 工具箱离线（超过 12 秒无心跳）-> 即使缓存有旧数据也直接隐藏胶囊
  currentMetrics = { tps: 72, cacheHitPct: 88, ctxPct: 35 };
  now += 15_000;
  renderHud();
  assert.equal(metricsPill.style.display, "none");
  assert.equal(metricsEmpty.style.display, "none");
  assert.equal(dock.style.display, "none");
  assert.equal(dock.attrs.get("data-agyt-host-online"), "0");
});

test("localization translates Environment settings texts and Search settings placeholder and restores losslessly", () => {
  const dict = JSON.parse(
    readFileSync(new URL("../src-tauri/src/zh_cn_dict.json", import.meta.url), "utf8")
  );
  const makeParent = () => ({ closest: () => null });
  const textNodes = [
    "Configure global network secrets and environment variables for your cloud environments.",
    "Network secrets",
    "+ Add secret",
    "Never exposed inside your environment. Injected by the proxy only on requests to allowed hosts.",
    "No global network secrets saved yet.",
    "Environment variables",
    "+ Add variable",
    "Available directly inside your environment. Code running in the environment can read these values.",
    "No global environment variables saved yet.",
  ].map((value) => ({ nodeValue: value, isConnected: true, parentElement: makeParent() }));

  const searchAttrs = new Map([["placeholder", "Search settings"]]);
  const searchInput = {
    isConnected: true,
    closest: () => null,
    getAttribute: (k) => searchAttrs.get(k) ?? null,
    setAttribute: (k, v) => searchAttrs.set(k, String(v)),
  };

  let idx = 0;
  const state = { cfg: { localizeZh: true } };
  const loc = runInNewContext(
    `const origTextMap = new WeakMap();
    const translatedNodes = new Set();
    const origPlaceholderMap = new WeakMap();
    const translatedPlaceholders = new Set();
    ${injectedFunction("getZhDict")}
    ${injectedFunction("translateDynamicUiText")}
    ${injectedFunction("isProtectedNode")}
    ${injectedFunction("isInsideChatMessageBody")}
    ${injectedFunction("restoreAllLocalization")}
    ${injectedFunction("applyLocalization")}
    ({ applyLocalization, restoreAllLocalization })`,
    {
      state,
      FALLBACK_DICT: {},
      window: { __agyToolkitZhDict: dict },
      NodeFilter: { SHOW_TEXT: 4 },
      document: {
        body: {},
        createTreeWalker: () => {
          idx = 0;
          return { nextNode: () => textNodes[idx++] || null };
        },
        querySelectorAll: (sel) =>
          sel.includes("placeholder") ? [searchInput] : [],
      },
    }
  );

  loc.applyLocalization();
  assert.equal(
    textNodes[0].nodeValue,
    "为您的云端环境配置全局网络密钥与环境变量。"
  );
  assert.equal(textNodes[1].nodeValue, "网络密钥");
  assert.equal(textNodes[2].nodeValue, "+ 添加密钥");
  assert.equal(
    textNodes[3].nodeValue,
    "绝不会暴露在您的环境内部，仅在向允许的主机发起请求时由代理自动注入。"
  );
  assert.equal(textNodes[4].nodeValue, "暂未保存任何全局网络密钥。");
  assert.equal(textNodes[5].nodeValue, "环境变量");
  assert.equal(textNodes[6].nodeValue, "+ 添加变量");
  assert.equal(
    textNodes[7].nodeValue,
    "在您的环境内部直接可用，环境中运行的代码可以读取这些值。"
  );
  assert.equal(textNodes[8].nodeValue, "暂未保存任何全局环境变量。");
  assert.equal(searchInput.getAttribute("placeholder"), "搜索设置");

  // 关闭汉化后全部正文与 placeholder 无损还原
  state.cfg.localizeZh = false;
  loc.applyLocalization();
  assert.equal(textNodes[1].nodeValue, "Network secrets");
  assert.equal(textNodes[5].nodeValue, "Environment variables");
  assert.equal(searchInput.getAttribute("placeholder"), "Search settings");
});

test("speed, TTFT, and context colors follow unified thresholds", () => {
  const makeEl = () => ({ style: {}, textContent: "", setAttribute() {}, classList: { toggle() {} } });
  const popModel = makeEl();
  const popTag = makeEl();
  const popFoot = makeEl();
  const popWdInfo = makeEl();
  const popWdSwitch = makeEl();
  const popWdSwitchLabel = makeEl();
  const popWdActionBtn = makeEl();
  const popSessions = makeEl();
  const popGrid = makeEl();
  const popCtxRow = makeEl();
  const popTrack = makeEl();
  const boxTpsV = makeEl();
  const boxTpsSub = makeEl();
  const boxCacheV = makeEl();
  const boxCacheSub = makeEl();
  const popCtxVal = makeEl();
  const popFill = makeEl();

  let currentMetrics = null;
  const renderPopover = runInNewContext(
    `${injectedFunction("formatCompactK")}\n${injectedFunction("renderPopover")}\nrenderPopover`,
    {
      state: { cfg: { showMetricsBar: true, watchdogEnabled: false } },
      getCurrentMetrics: () => currentMetrics,
      getCurConvState: () => ({ taskRetryCount: 0, circuitBroken: false }),
      popModel, popTag, popFoot, popWdInfo, popWdSwitch, popWdSwitchLabel, popWdActionBtn,
      popSessions, popGrid, popCtxRow, popTrack, boxTpsV, boxTpsSub, boxCacheV, boxCacheSub,
      popCtxVal, popFill,
    }
  );

  // 1. 流畅速度(>=100)、秒回延迟(<5s)、低上下文(<50%)
  currentMetrics = { tps: 105, ttftSec: 3.2, cacheHitPct: 90, ctxUsed: 200000, ctxMax: 512000, ctxPct: 39 };
  renderPopover();
  assert.equal(boxTpsV.style.color, "#34d399");
  assert.equal(boxTpsSub.style.color, "#6ee7b7");
  assert.equal(popCtxVal.style.color, "#7dd3fc");

  // 2. 正常速度(30~99)、常规延迟(5~12s)、中上下文(50~79%)
  currentMetrics = { tps: 51, ttftSec: 6.18, cacheHitPct: 97, ctxUsed: 260000, ctxMax: 512000, ctxPct: 50 };
  renderPopover();
  assert.equal(boxTpsV.style.color, "rgba(241, 245, 249, 0.96)");
  assert.equal(boxTpsSub.style.color, "rgba(164, 172, 190, 0.85)");
  assert.equal(popCtxVal.style.color, "#fbbf24");

  // 3. 偏慢速度(<30)、较慢延迟(12~25s)、高上下文(>=80%)
  currentMetrics = { tps: 24, ttftSec: 15.5, cacheHitPct: 75, ctxUsed: 410000, ctxMax: 512000, ctxPct: 80 };
  renderPopover();
  assert.equal(boxTpsV.style.color, "#fbbf24");
  assert.equal(boxTpsSub.style.color, "#fbbf24");
  assert.equal(popCtxVal.style.color, "#f87171");

  // 4. 明显卡顿延迟(>=25s)
  currentMetrics = { tps: 30, ttftSec: 25.0, ctxPct: 49 };
  renderPopover();
  assert.equal(boxTpsV.style.color, "rgba(241, 245, 249, 0.96)");
  assert.equal(boxTpsSub.style.color, "#f87171");
  assert.equal(popCtxVal.style.color, "#7dd3fc");
});
