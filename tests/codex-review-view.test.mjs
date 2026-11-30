import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { promisify } from "node:util";
import { createServer } from "vite";

// Runs in Chromium with the real component and mocked Tauri commands.
async function exerciseReviewView() {
  const { createElement, act } = await import("react");
  const { createRoot } = await import("react-dom/client");
  const { CodexReviewView } = await import("/src/components/CodexReviewView.tsx");
  window.IS_REACT_ACT_ENVIRONMENT = true;

  let config = {
    revision: "before",
    editable: true,
    canReset: false,
    values: {},
    diagnostics: [{ code: "invalidSetting", detail: "apiBaseUrl" }],
  };
  let saved;
  let modelRequests = 0;
  window.__TAURI_INTERNALS__ = { invoke: async (command, args) => {
    switch (command) {
      case "get_codex_review_settings": return { config, plugin: { installed: true } };
      case "get_codex_review_history": return { projects: [], entries: [], counts: {} };
      case "write_codex_review_settings":
        saved = args.change;
        config = { ...config, revision: "after", diagnostics: [] };
        return { config };
      case "run_codex_review_health":
        modelRequests++;
        return { models: [{ id: "fixture-model", efforts: [] }], storage: {}, notes: [] };
      case "fetch_codex_models":
        modelRequests++;
        return ["fixture-model"];
      default: throw new Error(command);
    }
  } };

  const root = createRoot(document.querySelector("#app"));
  await act(async () => root.render(createElement(CodexReviewView, { notify() {} })));
  const select = (selector) => document.querySelector(selector);
  const expect = (condition, message) => { if (!condition) throw new Error(message); };
  const click = (selector) => act(async () => select(selector).click());
  const change = (selector, value) => act(async () => {
    const input = select(selector);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const submit = 'button[type="submit"]';

  expect(!select(submit).disabled && select(submit).textContent.includes("清除无效 API"), "missing invalid API cleanup action");
  await change("#review-model", "manual-model");
  await click(submit);
  expect(saved?.revision === "before" && saved?.changes.apiBaseUrl === null, "cleanup must submit apiBaseUrl: null");
  expect(saved.changes.defaultModel === "manual-model", "cleanup must save other edits in the same patch");
  expect(!select(".review-diagnostic"), "cleanup diagnostic should be gone after save");

  const fetchModels = ".review-model-entry button";
  await click(fetchModels);
  await click(".review-model-list button");
  expect(!select(".review-catalog"), "selecting a model should collapse the catalog");
  await act(async () => select("#review-model").focus());
  expect(select(".review-model-list button") && modelRequests === 1, "focus must reopen the cached catalog");
  await click(".review-model-list button");
  await click("#review-model");
  expect(select(".review-model-list button") && modelRequests === 1, "click must reopen the cached catalog");
  await click(fetchModels);
  expect(modelRequests === 2, "explicit refresh should fetch again");

  await click(".review-segments button:nth-child(2)");
  await click("#review-model");
  expect(!select(".review-catalog"), "changing provider must clear the catalog");
  const url = 'input[placeholder="https://api.openai.com/v1"]';
  const key = 'input[type="password"]';
  await change(url, "https://example.test/v1");
  await change(key, "fixture-key");
  await click(fetchModels);
  expect(select(".review-catalog"), "custom API models should be available");
  await change(key, "updated-key");
  await click("#review-model");
  expect(!select(".review-catalog"), "editing the key must clear the catalog");
  await click(fetchModels);
  await change(url, "https://other.example.test/v1");
  await click("#review-model");
  expect(!select(".review-catalog") && modelRequests === 4, "editing the URL must clear the catalog without fetching");
}

const browser = [
  process.env.AGY_TEST_BROWSER,
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
].find((path) => path && existsSync(path));

test("review settings clear an invalid API and reopen models from the cache", {
  skip: browser ? false : "set AGY_TEST_BROWSER to a Chromium executable",
}, async () => {
  const fixture = `(${exerciseReviewView.toString()})().then(
    () => document.title = "PASSED",
    error => document.title = error.message,
  );`;
  const server = await createServer({
    server: { host: "127.0.0.1", port: 0, hmr: false },
    plugins: [{
      name: "review-test-fixture",
      resolveId: id => id === "virtual:review-test" ? "\0" + id : null,
      load: id => id === "\0virtual:review-test" ? fixture : null,
      configureServer({ middlewares }) {
        middlewares.use("/review-test.html", (_request, response) => {
          response.setHeader("Content-Type", "text/html; charset=utf-8");
          response.end('<!doctype html><title>Pending</title><main id="app"></main><script type="module" src="/@id/__x00__virtual:review-test"></script>');
        });
      },
    }],
  });
  const temp = await realpath(tmpdir());
  const profile = await mkdtemp(join(temp, "agy-review-browser-"));
  try {
    await server.listen();
    const url = `http://127.0.0.1:${server.httpServer.address().port}/review-test.html`;
    const { stdout } = await promisify(execFile)(browser, [
      "--headless", "--disable-gpu", "--no-first-run", `--user-data-dir=${profile}`,
      "--dump-dom", "--virtual-time-budget=10000", url,
    ], { timeout: 30000, windowsHide: true });
    assert.match(stdout, /<title>PASSED<\/title>/, stdout.match(/<title>(.*?)<\/title>/)?.[1]);
  } finally {
    await server.close();
    if (dirname(await realpath(profile)) === temp) await rm(profile, { recursive: true, force: true, maxRetries: 3 });
  }
});
