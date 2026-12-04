import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const script = readFileSync(new URL("../src-tauri/src/watchdog_handoff.js", import.meta.url), "utf8");

for (const [scenario, expected, remaining] of [
  ["disabled", /发送按钮未就绪/, ""],
  ["switched", /发送前会话已变化/, ""],
  ["cancelled", /操作已取消/, ""],
  ["user draft", /输入框内容已变化/, "用户草稿"],
  ["different editor", /发送前会话已变化/, "自动草稿"],
]) {
  test(`a failed send preserves editor ownership when rolling back (${scenario})`, async () => {
    let now = 0;
    let selected;
    let deletes = 0;
    const editor = {
      innerText: "", getClientRects: () => [1], focus() { document.activeElement = this; },
      closest: () => ({ querySelector: () => ({ disabled: true, offsetParent: {} }) }),
    };
    const replacement = { ...editor, innerText: "用户草稿" };
    const document = {
      querySelectorAll: () => [scenario === "different editor" && now ? replacement : editor],
      createRange: () => ({ selectNodeContents: (ed) => { selected = ed; } }),
      getSelection: () => ({ removeAllRanges() {}, addRange() {} }),
      execCommand(command) {
        assert.equal(command, "delete");
        assert.equal(selected, editor);
        selected.innerText = "";
        deletes++;
      },
    };
    const send = runInNewContext(script + "\nsendWatchdogText", {
      document, Date: { now: () => now }, getCancelBtn: () => null,
      insertComposerText: (ed, value) => { ed.innerText = value; return true; },
      setTimeout(fn, delay) {
        now += delay;
        if (scenario === "user draft") editor.innerText = "用户草稿";
        fn();
      },
    });
    await assert.rejects(send("自动草稿", () => {
      if (scenario === "cancelled" && now) throw Error("操作已取消");
      return scenario !== "switched" || !now;
    }), expected);
    assert.equal(editor.innerText, remaining);
    assert.equal(deletes, remaining === "" ? 1 : 0);
    assert.equal(replacement.innerText, "用户草稿");
  });
}

function setup({ wrongFolder = false, draft = "", stillRunning = false, switched = false, missedClicks = 0, reply = "就绪", probeError = false } = {}) {
  let now = 0;
  let cid = "source";
  const source = { id: cid, project: "project", folders: ["file:///checkout"], transcript: "transcript.jsonl", turn: 20 };
  const state = { workspace: source, cfg: { watchdogNewChat: true } };
  const location = { origin: "https://localhost", pathname: "/c/source", search: "?project=project" };
  const editor = { innerText: draft, getClientRects: () => [1], closest: () => document };
  const storage = new Map();
  const sent = [];
  const messages = [];
  let running = true;
  const link = { ...location, pathname: "/", isConnected: true, click() { if (missedClicks-- > 0) return; cid = ""; location.pathname = "/"; } };
  const document = {
    querySelector(selector) {
      if (selector.includes("contenteditable")) return editor;
      if (selector.includes('button[data-testid="send-button"]')) return { click() {
        sent.push(editor.innerText);
        messages.push({ textContent: editor.innerText });
        editor.innerText = "";
        cid = "child";
        location.pathname = "/c/child";
        state.workspace = { ...source, id: cid, idle: true, folders: wrongFolder ? ["file:///other"] : source.folders };
      } };
      assert.fail(selector);
    },
    querySelectorAll(selector) {
      if (selector.includes("contenteditable")) return [editor];
      if (selector.includes("project-header-actions")) return [link];
      if (selector.includes("agent-response")) return [{ innerText: reply }];
      if (selector.includes("user-message")) return messages;
      assert.fail(selector);
    }
  };
  const handoff = runInNewContext(script + "\nhandoffToNewChat", {
    state, location, document, URLSearchParams, Date: {now: () => now},
    window: { addEventListener() {}, removeEventListener() {} },
    navigator: { locks: { request: (_k, _o, fn) => fn(true) } }, crypto: {randomUUID: () => "unique"},
    localStorage: { getItem: k => storage.get(k), setItem: (k, v) => storage.set(k, v) },
    canExecuteRecovery: () => true, verifyRecoveryTarget: () => cid === "source",
    getCancelBtn: () => running ? {click() { if (!stillRunning) running = false; }} : null,
    findRetryBtn: () => probeError, isToolRunning: () => false, getCurrentConvId: () => cid,
    insertComposerText: (ed, text) => { ed.innerText = text; return true; },
    setTimeout(fn, delay) { now += delay; if (switched) cid = "unrelated"; state.workspace = {...state.workspace, idle: !running}; fn(); },
  });
  return { run: (mode = "stall") => handoff({convId: "source", mode}, 1), sent, storage, state };
}

test("a fresh chat receives the original transcript after the workspace handshake", async () => {
  const t = setup();
  await t.run();
  assert.equal(t.sent.length, 2);
  assert.match(t.sent[0], /就绪/);
  assert.match(t.sent[1], /transcript.jsonl/);
  assert.equal(t.storage.get("agy-toolkit-handoff:child"), "child");
  assert.match(t.state.lastEvent, /已收到/);
});

for (const [caseName, options, expected, sent] of [
  ["different worktree", {wrongFolder:true}, /工作目录不同/, 1],
  ["existing draft", {draft:"unfinished"}, /草稿/, 0],
  ["source still running", {stillRunning:true}, /未确认原任务已停止/, 0],
  ["navigation while stopping", {switched:true}, /原会话已变化/, 0],
]) {
  test(caseName, async () => {
    const t = setup(options);
    await assert.rejects(t.run, expected);
    assert.equal(t.sent.length, sent);
  });
}

test("recovery cannot start another child for a consumed turn or a handoff chat", async () => {
  for (const marker of ["turn:20", "turn:20:submitted", "child"]) {
    const t = setup();
    t.storage.set("agy-toolkit-handoff:source", marker);
    await assert.rejects(t.run, /已尝试/);
    assert.equal(t.sent.length, 0);
  }
});

test("a failed project navigation can retry the same idle turn", async () => {
  const t = setup({missedClicks: 1});
  await assert.rejects(t.run(), err => err.handoffRetryTurn === 20);
  assert.equal(t.sent.length, 0);
  assert.equal(t.storage.has("agy-toolkit-handoff:source"), false);
  await t.run("handoff-retry");
  assert.equal(t.sent.length, 2);
});

test("an English probe response hands off, an empty response or host error does not", async () => {
  const t = setup({reply: "Ready"});
  await t.run();
  assert.equal(t.sent.length, 2);
  for (const options of [{reply: ""}, {probeError: true}]) {
    const failed = setup(options);
    await assert.rejects(failed.run());
    assert.equal(failed.sent.length, 1);
  }
});
