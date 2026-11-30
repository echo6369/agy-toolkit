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
