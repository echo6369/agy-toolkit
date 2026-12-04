import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const readScript = (name) => readFileSync(
  new URL("../src-tauri/src/" + name + ".js", import.meta.url), "utf8"
);

test("主世界只发布可信右键事件的文件信息，隔离世界独立挂载菜单", () => {
  const attrs = new Map();
  const listeners = new Map();
  const styles = new Map();
  const callbacks = [];
  const root = {
    setAttribute: (key, value) => attrs.set(key, value),
    removeAttribute: (key) => attrs.delete(key),
  };
  const target = {
    nodeType: 1,
    closest() { return this; },
    __reactProps: { fileUri: "file:///D:/repo/README.md" },
  };
  const document = {
    documentElement: root,
    createElement: () => ({ remove() { styles.delete(this.id); } }),
    getElementById: (id) => styles.get(id),
    head: { appendChild(el) { el.parentElement = this; styles.set(el.id, el); } },
    querySelector: () => ({
      __reactFiber: { memoizedProps: { agentScripts: { workspaceScriptsDir: "file:///D:/repo/.agents" } } },
    }),
    addEventListener() {},
    removeEventListener() {},
  };
  const mainWindow = {
    addEventListener: (event, fn) => listeners.set(event, fn),
    removeEventListener: (event) => listeners.delete(event),
  };
  runInNewContext(readScript("file_context_metadata"), {
    window: mainWindow,
    document,
    setTimeout: (fn) => callbacks.push(fn),
  });
  const isolatedWindow = {
    addEventListener() {},
    removeEventListener() {},
    __agyToolkitFileAction() { throw new Error("未发起文件操作"); },
  };
  runInNewContext("(" + readScript("file_context_menu") + ")(nonce, [])", {
    window: isolatedWindow, document, nonce: "测试连接令牌", location: { href: "/" }, clearTimeout,
  });
  assert.equal(mainWindow.__agyToolkitFileAction, undefined);
  assert.equal(mainWindow.__agyToolkitFileMenu, undefined);
  assert.ok(isolatedWindow.__agyToolkitFileMenu);

  const click = listeners.get("contextmenu");
  click({ isTrusted: false, target, timeStamp: 10 });
  assert.equal(attrs.size, 0);
  click({ isTrusted: true, target, timeStamp: 11 });
  const raw = attrs.get("data-agyt-file-context-hint");
  assert.deepEqual(JSON.parse(raw), {
    eventTime: 11,
    pill: "file:///D:/repo/README.md",
    file: "file:///D:/repo/README.md",
    workspace: "file:///D:/repo",
  });
  assert.doesNotMatch(raw, /测试连接令牌/);
  callbacks[0]();
  assert.equal(attrs.size, 0);
  isolatedWindow.__agyToolkitFileMenu.destroy();
  mainWindow.__agyToolkitFileMetadata();
  assert.equal(listeners.size, 0);
  assert.equal(styles.size, 0);
});
