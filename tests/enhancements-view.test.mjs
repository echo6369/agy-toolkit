import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const source = readFileSync(new URL("../src/components/EnhancementsView.tsx", import.meta.url), "utf8");
const parsed = ts.createSourceFile("EnhancementsView.tsx", source, ts.ScriptTarget.Latest, true);
const handlers = new Map();
function collect(node) {
  if (ts.isVariableStatement(node)) {
    for (const declaration of node.declarationList.declarations) {
      handlers.set(declaration.name.getText(parsed), node.getText(parsed));
    }
  }
  ts.forEachChild(node, collect);
}
collect(parsed);
const names = ["handleSave", "handleSaveAndRestartProxy", "handleAddCustomApp", "handleRemoveCustomApp"];
const script = ts.transpileModule(names.map((name) => {
  assert.ok(handlers.has(name), name);
  return handlers.get(name);
}).join("\n"), { compilerOptions: { target: ts.ScriptTarget.ESNext } }).outputText;

function fixture({ fail = false, appliedProxyUrl = null } = {}) {
  const cfg = { watchdogEnabled: false, quickPhrases: [" 草稿 "], customOpenApps: [{ id: "old" }],
    proxyEnabled: true, proxyUrl: "http://localhost:1000" };
  let draft = cfg;
  let restartCalls = 0;
  const messages = [];
  const actions = runInNewContext(script + "\n({" + names.join(",") + "})", {
    cfg,
    setCfg: (value) => { draft = typeof value === "function" ? value(draft) : value; },
    setIdleSecInput() {}, setCountdownSecInput() {}, setMaxRetriesInput() {},
    setSaving() {}, setRestartingProxy() {}, loadDetectedApps() {},
    localizeBackendSyncMsg: (msg) => msg,
    locale: "zh",
    notify: (msg) => messages.push(msg),
    t: { enhancements: {
      proxyRestartedWithProxy: (url) => url,
      proxyRestartedDirect: "直连",
    } },
    newAppName: "Editor", newAppPath: "editor.exe", newAppArgs: "",
    setNewAppName() {}, setNewAppPath() {}, setNewAppArgs() {},
    api: {
      saveEnhancementConfig: async () => {
        if (fail) throw new Error("保存失败");
        return "已保存";
      },
      restartCurrentAgy: async () => {
        restartCalls++;
        return { appliedProxyUrl };
      },
    },
  });
  return { ...actions, messages, cfg, getDraft: () => draft, restartCalls: () => restartCalls };
}

test("代理配置保存失败时跳过重启，自定义应用列表恢复", async () => {
  const f = fixture({ fail: true });
  await f.handleSaveAndRestartProxy();
  assert.equal(f.restartCalls(), 0);
  assert.match(f.messages[0], /保存失败/);
  await f.handleAddCustomApp();
  assert.equal(f.getDraft().customOpenApps, f.cfg.customOpenApps);
  assert.equal(f.getDraft().quickPhrases, f.cfg.quickPhrases);
  await f.handleRemoveCustomApp("old");
  assert.equal(f.getDraft().customOpenApps, f.cfg.customOpenApps);
});

test("重启提示使用后端实际应用的代理地址", async () => {
  const f = fixture({ appliedProxyUrl: "http://localhost:2000" });
  await f.handleSaveAndRestartProxy();
  assert.equal(f.restartCalls(), 1);
  assert.equal(f.messages.at(-1), "http://localhost:2000");

  const direct = fixture();
  await direct.handleSaveAndRestartProxy();
  assert.equal(direct.messages.at(-1), "直连");
});
