import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const script = readFileSync(
  new URL("../src-tauri/src/christmas_theme.js", import.meta.url),
  "utf8"
);

function createMockEnv({ hasChatMessages = false, withFooterDock = false } = {}) {
  let chatVisible = hasChatMessages;

  function makeClassList() {
    const set = new Set();
    return {
      add: (...cls) => cls.forEach((c) => set.add(c)),
      remove: (...cls) => cls.forEach((c) => set.delete(c)),
      toggle: (c, force) => {
        if (force === undefined) {
          if (set.has(c)) set.delete(c);
          else set.add(c);
        } else if (force) set.add(c);
        else set.delete(c);
      },
      contains: (c) => set.has(c),
    };
  }

  function createEl(tag) {
    const listeners = new Map();
    const attrs = new Map();
    const children = [];
    const el = {
      tagName: tag.toUpperCase(),
      id: "",
      className: "",
      type: "",
      title: "",
      parentNode: null,
      children,
      style: {
        setProperty(k, v) {
          this[k] = v;
        },
      },
      classList: makeClassList(),
      _innerHTML: "",
      _textContent: "",
      innerHTMLWrites: 0,
      textContentWrites: 0,
      get firstChild() {
        return children.length ? children[0] : null;
      },
      get firstElementChild() {
        return children.length ? children[0] : null;
      },
      get lastElementChild() {
        return children.length ? children[children.length - 1] : null;
      },
      get parentElement() {
        return this.parentNode;
      },
      get previousElementSibling() {
        if (!this.parentNode) return null;
        const idx = this.parentNode.children.indexOf(this);
        return idx > 0 ? this.parentNode.children[idx - 1] : null;
      },
      hasAttribute(k) {
        return attrs.has(k);
      },
      get innerHTML() {
        return this._innerHTML;
      },
      set innerHTML(v) {
        this.innerHTMLWrites += 1;
        this._innerHTML = String(v);
        if (v === "") children.length = 0;
      },
      get textContent() {
        return this._textContent;
      },
      set textContent(v) {
        this.textContentWrites += 1;
        this._textContent = String(v);
      },
      setAttribute(k, v) {
        attrs.set(k, String(v));
      },
      getAttribute(k) {
        return attrs.has(k) ? attrs.get(k) : null;
      },
      removeAttribute(k) {
        attrs.delete(k);
      },
      appendChild(child) {
        child.parentNode = this;
        children.push(child);
        return child;
      },
      insertBefore(child, ref) {
        child.parentNode = this;
        const idx = children.indexOf(ref);
        if (idx >= 0) children.splice(idx, 0, child);
        else children.push(child);
        return child;
      },
      removeChild(child) {
        const idx = children.indexOf(child);
        if (idx >= 0) children.splice(idx, 1);
        child.parentNode = null;
        return child;
      },
      closest(sel) {
        const parts = sel.split(",").map((s) => s.trim());
        let cur = this;
        while (cur) {
          for (const part of parts) {
            if (
              part === "#agy-toolkit-footer-dock .agyt-metrics" &&
              (cur.className || "").includes("agyt-metrics")
            ) {
              return cur;
            }
            const attrMatch = /^\[([a-z0-9-]+)(?:="([^"]+)")?\]$/i.exec(part);
            if (attrMatch) {
              const [, k, v] = attrMatch;
              if (v === undefined ? cur.hasAttribute(k) : cur.getAttribute(k) === v) {
                return cur;
              }
            }
          }
          cur = cur.parentNode;
        }
        return null;
      },
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, []);
        listeners.get(type).push(fn);
      },
      removeEventListener(type, fn) {
        const list = listeners.get(type) || [];
        const idx = list.indexOf(fn);
        if (idx >= 0) list.splice(idx, 1);
      },
      dispatch(type, event = { stopPropagation() {} }) {
        for (const fn of [...(listeners.get(type) || [])]) fn(event);
      },
      getBoundingClientRect() {
        return { left: 100, top: 540, width: 620, height: 92, right: 720, bottom: 632 };
      },
      getContext() {
        return {
          setTransform() {},
          clearRect() {},
          beginPath() {},
          arc() {},
          fill() {},
          save() {},
          restore() {},
          translate() {},
          rotate() {},
          moveTo() {},
          lineTo() {},
          stroke() {},
          fillRect() {},
        };
      },
      querySelectorAll(sel) {
        const found = [];
        const visit = (node) => {
          for (const c of node.children || []) {
            const matchVial =
              sel.includes("data-agyt-xmas-vial]") &&
              c.getAttribute("data-agyt-xmas-vial") === "1";
            const matchInline =
              sel.includes("data-agyt-xmas-inline-vial") &&
              c.getAttribute("data-agyt-xmas-inline-vial") === "1";
            const matchInlineHost =
              sel.includes("data-agyt-xmas-vial-inline") &&
              c.getAttribute("data-agyt-xmas-vial-inline") === "1";
            const matchInlineMetric =
              sel.includes("data-agyt-xmas-inline-metric") &&
              c.hasAttribute("data-agyt-xmas-inline-metric") &&
              (!sel.includes('="') ||
                sel.includes(`="${c.getAttribute("data-agyt-xmas-inline-metric")}"`));
            const matchMetricHost =
              sel.includes("data-agyt-xmas-metric-inline") &&
              c.hasAttribute("data-agyt-xmas-metric-inline");
            const matchChip =
              sel === ".agyt-chip" && (c.className || "").includes("agyt-chip");
            const matchMenu =
              sel.includes('[role="menu"]') && c.getAttribute("role") === "menu";
            const matchQuotaBar =
              sel === ".agyt-xmas-quota-bar" &&
              (c.className || "").includes("agyt-xmas-quota-bar");
            const matchMenuClean =
              sel.includes("[data-agyt-xmas-menu]") &&
              (c.hasAttribute("data-agyt-xmas-menu") ||
                c.hasAttribute("data-agyt-xmas-menu-host") ||
                c.hasAttribute("data-agyt-xmas-upsell") ||
                c.hasAttribute("data-agyt-xmas-usage-group"));
            const matchDivSec =
              sel === "div, section" && (c.tagName === "DIV" || c.tagName === "SECTION");
            const matchModelNodes =
              sel === "div, section, footer, a, button" &&
              ["DIV", "SECTION", "FOOTER", "A", "BUTTON"].includes(c.tagName);
            const matchBtn =
              (sel === "button" ||
                sel.includes('button, [role="button"]') ||
                sel.includes('button, a, [role="button"]')) &&
              (c.tagName === "BUTTON" ||
                c.getAttribute("role") === "button" ||
                (sel.includes(" a,") && c.tagName === "A"));
            const matchBtnClean =
              sel.includes("[data-agyt-xmas-plus]") &&
              (c.hasAttribute("data-agyt-xmas-plus") || c.hasAttribute("data-agyt-xmas-mic"));
            const matchMenubar =
              sel.includes('[role="menubar"]') && c.getAttribute("role") === "menubar";
            const matchAside =
              sel.includes("aside") &&
              (c.tagName === "ASIDE" ||
                c.tagName === "NAV" ||
                (c.getAttribute("data-testid") || "").includes("sidebar"));
            const matchConvLink =
              sel.includes('a[href*="/c/"]') &&
              c.tagName === "A" &&
              (c.getAttribute("href") || "").includes("/c/");
            const matchSidebarClean =
              sel.includes("[data-agyt-xmas-sidebar]") &&
              (c.hasAttribute("data-agyt-xmas-sidebar") ||
                c.hasAttribute("data-agyt-xmas-sidebar-surface") ||
                c.hasAttribute("data-agyt-xmas-new-chat") ||
                c.hasAttribute("data-agyt-xmas-active-conv"));
            const matchSidebarAttr =
              (sel === "[data-agyt-xmas-sidebar]" && c.hasAttribute("data-agyt-xmas-sidebar")) ||
              (sel === "[data-agyt-xmas-sidebar-surface]" &&
                c.hasAttribute("data-agyt-xmas-sidebar-surface")) ||
              (sel === "[data-agyt-xmas-new-chat]" && c.hasAttribute("data-agyt-xmas-new-chat")) ||
              (sel === "[data-agyt-xmas-active-conv]" &&
                c.hasAttribute("data-agyt-xmas-active-conv"));
            const matchDivSecNav =
              sel === "div, section, nav" &&
              (c.tagName === "DIV" || c.tagName === "SECTION" || c.tagName === "NAV");
            if (
              matchVial ||
              matchInline ||
              matchInlineHost ||
              matchInlineMetric ||
              matchMetricHost ||
              matchChip ||
              matchMenu ||
              matchQuotaBar ||
              matchMenuClean ||
              matchDivSec ||
              matchModelNodes ||
              matchBtn ||
              matchBtnClean ||
              matchMenubar ||
              matchAside ||
              matchConvLink ||
              matchSidebarClean ||
              matchSidebarAttr ||
              matchDivSecNav
            ) {
              found.push(c);
            }
            visit(c);
          }
        };
        visit(this);
        return found;
      },
      querySelector(sel) {
        if (sel === ".agyt-metrics") {
          return this.children.find((c) => (c.className || "").includes("agyt-metrics")) || null;
        }
        if (sel === '[data-agyt-tps-chip="1"]') {
          return this.children.find((c) => c.getAttribute("data-agyt-tps-chip") === "1") || null;
        }
        if (sel === '[data-agyt-cache-chip="1"]') {
          return this.children.find((c) => c.getAttribute("data-agyt-cache-chip") === "1") || null;
        }
        if (sel === '[data-agyt-ctx-chip="1"]') {
          return this.children.find((c) => c.getAttribute("data-agyt-ctx-chip") === "1") || null;
        }
        if (
          sel.includes("data-agyt-xmas-vial") ||
          sel.includes("data-agyt-xmas-inline-vial") ||
          sel.includes("data-agyt-xmas-inline-metric")
        ) {
          return this.querySelectorAll(sel)[0] || null;
        }
        if (sel === ".agyt-xmas-vial-pct") return this._pctEl || null;
        if (sel === ".agyt-xmas-vial-cap") return this._capEl || null;
        if (sel === ".surface-composer-card") {
          return this.children.find((c) => (c.className || "").includes("surface-composer-card")) || null;
        }
        if (sel === 'a[href*="/c/"]') {
          return this.querySelectorAll(sel)[0] || null;
        }
        return null;
      },
    };
    return el;
  }

  const head = createEl("head");
  const body = createEl("body");
  const documentElement = createEl("html");

  const composerCard = createEl("div");
  composerCard.className = "surface-composer-card";
  const editor = createEl("div");
  const footer = createEl("div");
  footer.className = "agy-composer-footer";
  const leftGroup = createEl("div");
  const plusBtn = createEl("button");
  plusBtn.textContent = "+";
  leftGroup.appendChild(plusBtn);
  const rightGroup = createEl("div");
  const micBtn = createEl("button");
  micBtn.setAttribute("aria-label", "Voice input");
  const sendBtn = createEl("button");
  sendBtn.setAttribute("data-testid", "input-send-button");
  rightGroup.appendChild(micBtn);
  rightGroup.appendChild(sendBtn);
  let dockEl = null;
  let tpsChipEl = null;
  let cacheChipEl = null;
  let ctxChipEl = null;
  if (withFooterDock) {
    dockEl = createEl("div");
    dockEl.id = "agy-toolkit-footer-dock";
    const metricsPill = createEl("div");
    metricsPill.className = "agyt-pill agyt-metrics";
    tpsChipEl = createEl("span");
    tpsChipEl.className = "agyt-chip";
    tpsChipEl.setAttribute("data-agyt-tps-chip", "1");
    cacheChipEl = createEl("span");
    cacheChipEl.className = "agyt-chip";
    cacheChipEl.setAttribute("data-agyt-cache-chip", "1");
    ctxChipEl = createEl("span");
    ctxChipEl.className = "agyt-chip";
    ctxChipEl.setAttribute("data-agyt-ctx-chip", "1");
    metricsPill.appendChild(tpsChipEl);
    metricsPill.appendChild(cacheChipEl);
    metricsPill.appendChild(ctxChipEl);
    dockEl.appendChild(metricsPill);
    leftGroup.appendChild(dockEl);
  }
  footer.appendChild(leftGroup);
  footer.appendChild(rightGroup);
  composerCard.appendChild(editor);
  composerCard.appendChild(footer);

  composerCard.querySelector = (sel) => {
    if (sel.includes("contenteditable")) return editor;
    if (sel === ".agy-composer-footer") return footer;
    return null;
  };
  body.appendChild(composerCard);

  let rafSeq = 0;
  const activeRafs = new Set();
  const winListeners = new Map();
  const docListeners = new Map();
  let observerDisconnected = false;

  const document = {
    head,
    body,
    documentElement,
    hidden: false,
    createElement: createEl,
    getElementById(id) {
      if (id === "agy-toolkit-footer-dock") return dockEl;
      return null;
    },
    querySelector(sel) {
      if (sel.includes("agent-response")) return chatVisible ? {} : null;
      return null;
    },
    querySelectorAll(sel) {
      if (sel === ".surface-composer-card") return [composerCard];
      if (
        sel.includes("data-agyt-xmas-vial") ||
        sel.includes("data-agyt-xmas-inline-vial") ||
        sel.includes("data-agyt-xmas-vial-inline") ||
        sel.includes("data-agyt-xmas-inline-metric") ||
        sel.includes("data-agyt-xmas-metric-inline")
      ) {
        return footer.querySelectorAll(sel);
      }
      return body.querySelectorAll(sel);
    },
    addEventListener(type, fn) {
      if (!docListeners.has(type)) docListeners.set(type, new Set());
      docListeners.get(type).add(fn);
    },
    removeEventListener(type, fn) {
      docListeners.get(type)?.delete(fn);
    },
    dispatchClick(target) {
      for (const fn of [...(docListeners.get("click") || [])]) {
        fn({ target, clientX: 200, clientY: 600 });
      }
    },
  };

  const location = { pathname: "/" };
  const window = {
    innerWidth: 1280,
    innerHeight: 800,
    devicePixelRatio: 2,
    document,
    location,
    navigator: { language: "zh-CN" },
    matchMedia: () => ({ matches: false }),
    getComputedStyle: (el) => ({
      borderRadius: "16px",
      backgroundColor: (el && el._computedBg) || "rgba(0, 0, 0, 0)",
    }),
    requestAnimationFrame() {
      const id = ++rafSeq;
      activeRafs.add(id);
      return id;
    },
    cancelAnimationFrame(id) {
      activeRafs.delete(id);
    },
    addEventListener(type, fn) {
      if (!winListeners.has(type)) winListeners.set(type, new Set());
      winListeners.get(type).add(fn);
    },
    removeEventListener(type, fn) {
      winListeners.get(type)?.delete(fn);
    },
  };

  class MockObserver {
    observe() {}
    unobserve() {}
    disconnect() {
      observerDisconnected = true;
    }
  }

  runInNewContext(script, {
    window,
    document,
    location,
    navigator: window.navigator,
    MutationObserver: MockObserver,
    ResizeObserver: MockObserver,
    setTimeout,
    clearTimeout,
    Date,
    Math,
  });

  return {
    api: window.__agyToolkitChristmasTheme,
    head,
    body,
    footer,
    tpsChipEl,
    cacheChipEl,
    ctxChipEl,
    plusBtn,
    micBtn,
    location,
    createEl,
    document,
    docListeners,
    documentElement,
    activeRafs,
    winListeners,
    setChatVisible: (v) => {
      chatVisible = v;
    },
    isObserverDisconnected: () => observerDisconnected,
  };
}

const SAMPLE_HOME = {
  updatedAt: "12:30",
  rtoday: {
    totalTokens: 120000,
    totalCalls: 9,
    cacheHitRate: 91.2,
    conversationCount: 2,
    primaryModel: "Gemini 4 Neon",
    booksEquivalent: 1.2,
    activeDays: 1,
    streakDays: 5,
    peakHourLabel: "12:00-14:00",
    todayTokens: 120000,
    todayCalls: 9,
    heatmap: [{ date: "2026-12-04", tokens: 120000, calls: 9, level: 4 }],
    topModels: [{ model: "Gemini 4 Neon", tokens: 120000, calls: 9, sharePct: 100 }],
  },
  r7d: {
    totalTokens: 520000,
    totalCalls: 42,
    cacheHitRate: 84.5,
    conversationCount: 6,
    primaryModel: "Gemini 4 Neon",
    booksEquivalent: 5.2,
    activeDays: 5,
    streakDays: 5,
    peakHourLabel: "20:00-22:00",
    todayTokens: 120000,
    todayCalls: 9,
    heatmap: [{ date: "2026-12-04", tokens: 120000, calls: 9, level: 4 }],
    topModels: [{ model: "Gemini 4 Neon", tokens: 520000, calls: 42, sharePct: 100 }],
  },
  r30d: {
    totalTokens: 1420000,
    totalCalls: 128,
    cacheHitRate: 88.9,
    conversationCount: 18,
    primaryModel: "Gemini 4 Neon",
    booksEquivalent: 14.2,
    activeDays: 14,
    streakDays: 7,
    peakHourLabel: "20:00-22:00",
    todayTokens: 120000,
    todayCalls: 9,
    heatmap: [{ date: "2026-12-04", tokens: 120000, calls: 9, level: 4 }],
    topModels: [{ model: "Gemini 4 Neon", tokens: 1420000, calls: 128, sharePct: 100 }],
  },
  rall: {
    totalTokens: 2500000,
    totalCalls: 220,
    cacheHitRate: 86.2,
    conversationCount: 30,
    primaryModel: "Gemini 4 Neon",
    booksEquivalent: 25.0,
    activeDays: 22,
    streakDays: 7,
    peakHourLabel: "20:00-22:00",
    todayTokens: 120000,
    todayCalls: 9,
    heatmap: [{ date: "2026-12-04", tokens: 120000, calls: 9, level: 4 }],
    topModels: [{ model: "Gemini 4 Neon", tokens: 2500000, calls: 220, sharePct: 100 }],
  },
};

test("mounts v16 Christmas theme cleanly without mascot squad, garland, pine horizon, Today tab, or vial-ready badge", () => {
  const env = createMockEnv({ withFooterDock: true });
  assert.equal(env.api.version, "xmas-prism-v16");

  const mounted = env.api.sync({
    enabled: true,
    preset: "aurora",
    snowIntensity: "normal",
    opticalPrism: true,
    fairyLights: true,
    contextVial: true,
    homeDashboard: true,
    chinese: true,
    metrics: { ctxUsed: 240000, ctxMax: 512000, ctxPct: 46.8, tps: 74.8, cacheHitPct: 88.9 },
    homeSummary: SAMPLE_HOME,
  });

  assert.equal(mounted, true);
  assert.equal(env.documentElement.getAttribute("data-agyt-xmas-preset"), "aurora");
  const stage = env.body.children.find((el) => el.id === "agy-toolkit-christmas-composer-stage");
  assert.equal(
    stage.children.some((el) => el.className === "agyt-xmas-mascot-squad"),
    false,
    "mascot squad should be removed"
  );
  assert.equal(
    stage.children.some((el) => el.className === "agyt-xmas-speech"),
    false,
    "mascot speech bubble should be removed"
  );
  // 存在原生指标胶囊时，速度（流星）、缓存（积雪圣诞树）、上下文（雪景瓶）三枚图标统一内嵌融合
  assert.equal(env.api.getState().inlineVialCount, 1);
  assert.equal(env.api.getState().vialCount, 1);
  assert.equal(env.ctxChipEl.getAttribute("data-agyt-xmas-vial-inline"), "1");
  assert.equal(env.tpsChipEl.getAttribute("data-agyt-xmas-metric-inline"), "tps");
  assert.equal(env.cacheChipEl.getAttribute("data-agyt-xmas-metric-inline"), "cache");
  const speedWrap = env.tpsChipEl.querySelector('[data-agyt-xmas-inline-metric="tps"]');
  const cacheWrap = env.cacheChipEl.querySelector('[data-agyt-xmas-inline-metric="cache"]');
  const vialWrap = env.ctxChipEl.querySelector('[data-agyt-xmas-inline-vial="1"]');
  assert.ok(speedWrap && speedWrap.innerHTML.includes("agyt-xmas-speed-svg"));
  assert.ok(cacheWrap && cacheWrap.innerHTML.includes("agyt-xmas-cache-svg"));
  assert.equal(cacheWrap.style["--cache-tree-mid"], "#10b981");
  // 不得设置破坏观感的原生 title 提示
  assert.equal(vialWrap.title, "");
  assert.equal(speedWrap.title, "");
  assert.equal(cacheWrap.title, "");

  // 三枚图标各自独立触发专属特效，点击胶囊空白处不触发额外晃动
  const baseSlosh = env.api.getState().vialSlosh;
  env.document.dispatchClick(env.tpsChipEl.parentNode);
  assert.equal(env.api.getState().burstCount, 0);
  assert.equal(env.api.getState().meteorCount, 0);
  assert.equal(env.api.getState().vialSlosh, baseSlosh);

  env.document.dispatchClick(speedWrap);
  assert.ok(env.api.getState().meteorCount > 0, "clicking golden star should launch meteors");
  assert.equal(env.api.getState().vialSlosh, baseSlosh, "clicking star should not slosh vial");

  const burstsAfterStar = env.api.getState().burstCount;
  env.document.dispatchClick(cacheWrap);
  assert.ok(env.api.getState().burstCount > burstsAfterStar, "clicking tree should spawn celebration bursts");
  assert.equal(env.api.getState().vialSlosh, baseSlosh, "clicking tree should not slosh vial");

  const burstsAfterTree = env.api.getState().burstCount;
  env.document.dispatchClick(vialWrap);
  assert.ok(env.api.getState().burstCount > burstsAfterTree, "clicking vial should spawn snow crystals");
  assert.ok(env.api.getState().vialSlosh > baseSlosh, "clicking vial should slosh liquid");

  // 校验雪景瓶液体颜色阈值：< 50% 主题主色、50%~79% 琥珀黄、>= 80% 玫瑰红
  assert.equal(vialWrap.style["--vial-color"], "#34d399");
  env.api.sync({
    enabled: true,
    preset: "aurora",
    contextVial: true,
    metrics: { ctxUsed: 256000, ctxMax: 512000, ctxPct: 50 },
  });
  assert.equal(vialWrap.style["--vial-color"], "#fbbf24");
  env.api.sync({
    enabled: true,
    preset: "aurora",
    contextVial: true,
    metrics: { ctxUsed: 410000, ctxMax: 512000, ctxPct: 80 },
  });
  assert.equal(vialWrap.style["--vial-color"], "#fb7185");

  assert.equal(env.api.getState().homeVisible, true);

  const homeEl = env.body.children.find((el) => el.id === "agy-toolkit-christmas-home");
  const horizonEl = env.body.children.find((el) => el.id === "agy-toolkit-christmas-horizon");
  const garlandEl = env.body.children.find((el) => el.id === "agy-toolkit-christmas-garland");
  assert.equal(homeEl.innerHTML.includes('data-range="today"'), false, "home card should omit redundant Today range button");
  assert.ok(homeEl.innerHTML.includes('data-range="7d"'), "home card should offer 7D range");
  assert.ok(homeEl.innerHTML.includes('data-range="30d"'), "home card should offer 30D range");
  assert.ok(homeEl.innerHTML.includes('data-range="all"'), "home card should offer All range");
  assert.equal(horizonEl, undefined, "pine forest horizon should be removed");
  assert.equal(garlandEl, undefined, "top garland should be removed");
  assert.equal(homeEl.innerHTML.includes("雪景瓶就绪"), false, "home card should not show 512K vial-ready badge");
  assert.equal(homeEl.innerHTML.includes("Vial Ready"), false, "home card should not show English vial-ready badge");
  assert.equal(homeEl.innerHTML.includes("相当于写下"), false, "home card should not show books hero stat");
  assert.equal(homeEl.innerHTML.includes("agyt-xmas-hero-sub"), false, "home card should not show cumulative hero subline");
  assert.equal(env.plusBtn.getAttribute("data-agyt-xmas-plus"), "1", "plus button should be highlighted");
  assert.equal(env.micBtn.getAttribute("data-agyt-xmas-mic"), "1", "mic button should be highlighted");
  assert.ok(homeEl.innerHTML.includes("Gemini 4 Neon"), "home card should render top model");
  assert.equal(homeEl.innerHTML.includes("零风控"), false, "home card must stay aesthetically clean");
  assert.equal(homeEl.innerHTML.includes("本地只读"), false, "home card must stay aesthetically clean");

  const styleEl = env.head.children.find((el) => el.id === "agy-toolkit-christmas-style");
  const initialWrites = styleEl.textContentWrites;

  // 心跳同步相同配置不重写样式表
  env.api.sync({
    enabled: true,
    preset: "aurora",
    snowIntensity: "normal",
    opticalPrism: true,
    fairyLights: true,
    contextVial: true,
    homeDashboard: true,
    chinese: true,
    metrics: { ctxUsed: 240000, ctxMax: 512000, ctxPct: 46.8 },
    homeSummary: SAMPLE_HOME,
  });
  assert.equal(styleEl.textContentWrites, initialWrites);

  // 一旦进入有消息的对话，首页看板自动隐藏
  env.setChatVisible(true);
  env.api.sync({
    enabled: true,
    preset: "aurora",
    snowIntensity: "normal",
    opticalPrism: true,
    fairyLights: true,
    contextVial: true,
    homeDashboard: true,
    chinese: true,
  });
  assert.equal(env.api.getState().homeVisible, false);

  env.api.destroy();
  assert.equal(env.plusBtn.getAttribute("data-agyt-xmas-plus"), null);
  assert.equal(env.micBtn.getAttribute("data-agyt-xmas-mic"), null);
  assert.equal(env.tpsChipEl.getAttribute("data-agyt-xmas-metric-inline"), null);
  assert.equal(env.cacheChipEl.getAttribute("data-agyt-xmas-metric-inline"), null);
  assert.equal(env.tpsChipEl.children.length, 0);
  assert.equal(env.cacheChipEl.children.length, 0);
});

test("disabling Christmas theme removes vials, home card, and all listeners losslessly", () => {
  // 1. 未开启用量胶囊（无 footer dock）时，即使传入真实 metrics 也绝不生成独立 512K 雪景瓶
  const noDockEnv = createMockEnv({ withFooterDock: false });
  noDockEnv.api.sync({
    enabled: true,
    preset: "frost",
    snowIntensity: "normal",
    contextVial: true,
    metrics: { ctxUsed: 120000, ctxMax: 512000, ctxPct: 23.4 },
    homeDashboard: true,
    homeSummary: SAMPLE_HOME,
  });
  assert.equal(noDockEnv.api.getState().vialCount, 0, "vial must be bound to metrics capsule and never render standalone");
  noDockEnv.api.destroy();

  // 2. 开启用量胶囊时：无数据隐藏、有数据显示内嵌雪景瓶、工具箱离线立刻隐藏、关闭主题无损还原
  const env = createMockEnv({ withFooterDock: true });
  env.api.sync({
    enabled: true,
    preset: "frost",
    snowIntensity: "normal",
    contextVial: true,
    homeDashboard: true,
    homeSummary: SAMPLE_HOME,
  });
  assert.equal(env.api.getState().active, true);
  assert.equal(env.api.getState().vialCount, 0);
  assert.equal(env.api.getState().homeVisible, true);

  env.api.sync({
    enabled: true,
    preset: "frost",
    snowIntensity: "normal",
    contextVial: true,
    homeDashboard: true,
    metrics: { ctxUsed: 120000, ctxMax: 512000, ctxPct: 23.4 },
    homeSummary: SAMPLE_HOME,
  });
  assert.equal(env.api.getState().vialCount, 1);
  assert.equal(env.api.getState().inlineVialCount, 1);

  env.api.markHostOffline();
  assert.equal(env.api.getState().vialCount, 0);

  env.api.sync({
    enabled: true,
    preset: "frost",
    snowIntensity: "normal",
    contextVial: true,
    homeDashboard: true,
    metrics: { ctxUsed: 120000, ctxMax: 512000, ctxPct: 23.4 },
    homeSummary: SAMPLE_HOME,
  });
  assert.equal(env.api.getState().vialCount, 1);

  const res = env.api.sync({ enabled: false });
  assert.equal(res, false);
  assert.equal(env.api.getState().active, false);
  assert.equal(env.api.getState().vialCount, 0);
  assert.equal(env.api.getState().homeVisible, false);
  assert.equal(env.activeRafs.size, 0);
  assert.equal(env.isObserverDisconnected(), true);
  assert.equal(env.documentElement.getAttribute("data-agyt-xmas-preset"), null);
  assert.equal(env.documentElement.getAttribute("data-agyt-xmas-home"), null);
  assert.equal(
    env.body.children.filter((el) => el.getAttribute("data-agyt-xmas") === "1").length,
    0
  );
  assert.equal(env.winListeners.get("resize")?.size ?? 0, 0);
  assert.equal(env.winListeners.get("pointermove")?.size ?? 0, 0);
  assert.equal(env.docListeners.get("click")?.size ?? 0, 0);
});

test("enhances model & usage popovers, hides upsell, injects quota bars, and restores losslessly", () => {
  const env = createMockEnv();
  const modelMenu = env.createEl("div");
  modelMenu.setAttribute("role", "menu");
  modelMenu.getBoundingClientRect = () => ({ left: 20, top: 80, width: 320, height: 340 });
  modelMenu.textContent = "模型 Gemini 4 Neon 查看用量明细 Google AI Pro Upgrade to AI Ultra";
  const upsell = env.createEl("div");
  upsell.textContent = "Google AI Pro Higher limits on AI Ultra Upgrade to AI Ultra";
  modelMenu.appendChild(upsell);
  env.body.appendChild(modelMenu);

  const usageMenu = env.createEl("div");
  usageMenu.setAttribute("role", "menu");
  usageMenu.getBoundingClientRect = () => ({ left: 340, top: 200, width: 300, height: 240 });
  usageMenu.textContent = "用量 Gemini 模型 周限额 60% left Resets in 4d 1h";
  const row = env.createEl("div");
  row.textContent = "周限额 60% left";
  usageMenu.appendChild(row);
  env.body.appendChild(usageMenu);

  env.api.sync({ enabled: true, preset: "aurora", chinese: true });

  const styleEl = env.head.children.find((el) => el.id === "agy-toolkit-christmas-style");
  const menuRuleMatch = /\[data-agyt-xmas-menu="model"\][\s\S]*?\}/.exec(styleEl.textContent);
  assert.ok(menuRuleMatch, "menu CSS rule should exist");
  assert.equal(
    /^\s*position\s*:/m.test(menuRuleMatch[0]),
    false,
    "menu styling must NEVER override fixed/absolute portal positioning"
  );
  assert.equal(
    /^\s*overflow\s*:/m.test(menuRuleMatch[0]),
    false,
    "menu styling must NEVER force overflow:hidden on menus/submenus"
  );

  assert.equal(modelMenu.getAttribute("data-agyt-xmas-menu"), "model");
  assert.equal(upsell.getAttribute("data-agyt-xmas-upsell"), "1");
  assert.equal(usageMenu.getAttribute("data-agyt-xmas-menu"), "usage");
  const quotaBar = row.children.find((c) => (c.className || "").includes("agyt-xmas-quota-bar"));
  assert.ok(quotaBar, "usage row should receive a glowing quota progress bar");
  assert.equal(quotaBar.children[0].style.width, "60%");

  env.api.sync({ enabled: false });
  assert.equal(modelMenu.getAttribute("data-agyt-xmas-menu"), null);
  assert.equal(upsell.getAttribute("data-agyt-xmas-upsell"), null);
  assert.equal(usageMenu.getAttribute("data-agyt-xmas-menu"), null);
  assert.equal(row.children.length, 0, "quota bar should be cleaned up on disable");
});

test("keeps left conversation sidebar untinted and clears any legacy sidebar markers", () => {
  const env = createMockEnv();
  env.location.pathname = "/c/conv-active-1234";

  const sidebar = env.createEl("aside");
  sidebar.setAttribute("data-agyt-xmas-sidebar", "1");
  sidebar.getBoundingClientRect = () => ({ left: 0, top: 36, width: 260, height: 760 });
  sidebar.textContent = "+ 新建会话 自动化 插件 已置顶 先锋服版本号查询 项目列表";

  const innerSurface = env.createEl("div");
  innerSurface.setAttribute("data-agyt-xmas-sidebar-surface", "1");
  const newChatBtn = env.createEl("button");
  newChatBtn.setAttribute("data-agyt-xmas-new-chat", "1");
  newChatBtn.textContent = "+ 新建会话";
  const activeConv = env.createEl("a");
  activeConv.setAttribute("href", "/c/conv-active-1234");
  activeConv.setAttribute("data-agyt-xmas-active-conv", "1");
  activeConv.textContent = "先锋服版本号查询";

  innerSurface.appendChild(newChatBtn);
  innerSurface.appendChild(activeConv);
  sidebar.appendChild(innerSurface);
  env.body.appendChild(sidebar);

  env.api.sync({ enabled: true, preset: "aurora", chinese: true });

  const styleEl = env.head.children.find((el) => el.id === "agy-toolkit-christmas-style");
  assert.equal(styleEl.textContent.includes('data-agyt-xmas-sidebar="1"'), false);
  assert.equal(sidebar.getAttribute("data-agyt-xmas-sidebar"), null);
  assert.equal(innerSurface.getAttribute("data-agyt-xmas-sidebar-surface"), null);
  assert.equal(newChatBtn.getAttribute("data-agyt-xmas-new-chat"), null);
  assert.equal(activeConv.getAttribute("data-agyt-xmas-active-conv"), null);
});
