(() => {
  // React 属性只在主世界可读。这里只传递页面本身可见的路径，不提供本地操作接口。
  const KEY = '__agyToolkitFileMetadata';
  window[KEY]?.();
  // 升级自旧版工具箱时，顺手清理可能遗留在主世界的旧文件右键菜单实例。
  try { window.__agyToolkitFileMenu?.destroy?.(); } catch {}
  const FILE_PILL_SELECTOR = [
    '[data-testid="entity-pill"]',
    '.inline-pill',
    'a[href^="file:"]',
    'a[href^="vscode-file:"]',
    'a[href^="antigravity-ide://file"]',
    '[data-testid="attached-context-pill"]',
    '[data-testid="user-message-document-chip"]',
    '[data-testid="artifact-card"]',
    '[data-testid="bubble-artifact-card"]',
    '[data-testid="artifact-row"]',
    '[data-testid="diff-line-count"]',
  ].join(', ');

  function readFiberFileHint(el, maxDepth = 22) {
    if (!el || typeof el !== 'object') return '';
    try {
      const fk = Object.keys(el).find((k) => k.startsWith('__reactFiber') || k.startsWith('__reactProps'));
      if (!fk || !el[fk]) return '';
      let cur = el[fk];
      for (let d = 0; d < maxDepth && cur; d++, cur = cur.return) {
        if (typeof cur.key === 'string' && (cur.key.startsWith('file://') || /^[A-Za-z]:[\\/]/.test(cur.key) || cur.key.startsWith('/'))) {
          return cur.key;
        }
        const p = cur.memoizedProps || (d === 0 ? cur : null);
        if (!p || typeof p !== 'object') continue;
        const direct = p.fileUri || p.uri || p.filePath || p.absoluteUri || p.href ||
          p['data-uri'] || p['data-active-file-uri'] || p['data-file-uri'];
        if (typeof direct === 'string' && (direct.startsWith('file://') || /[\\/]/.test(direct))) {
          return direct;
        }
        if (p.fileDiff && typeof p.fileDiff.uri === 'string') {
          return p.fileDiff.uri;
        }
        const resObj = p.parsedUri || p.resource;
        if (resObj && typeof resObj === 'object') {
          const objPath = resObj.fsPath || resObj.path || '';
          if (typeof objPath === 'string' && (objPath.startsWith('file://') || /[\\/]/.test(objPath))) {
            return objPath;
          }
        }
        if (Array.isArray(p.artifactUris) && typeof p.artifactUris[0] === 'string') {
          return p.artifactUris[0];
        }
        if (typeof p.title === 'string' && (p.title.startsWith('file://') || /^[A-Za-z]:[\\/]/.test(p.title) || p.title.startsWith('/'))) {
          return p.title;
        }
      }
    } catch {}
    return '';
  }

  function readWorkspaceHint() {
    const composer = document.querySelector(
      '[data-testid="agent-input-box"], [contenteditable="true"][aria-label="Message input"]'
    );
    if (!composer) return '';
    try {
      const key = Object.keys(composer).find((name) => name.startsWith('__reactFiber'));
      let fiber = key ? composer[key] : null;
      for (let i = 0; i < 10 && fiber; i++, fiber = fiber.return) {
        const uri = fiber.memoizedProps?.agentScripts?.workspaceScriptsDir;
        if (typeof uri === 'string' && uri.startsWith('file://')) {
          const root = uri.replace(/[\\/]\.(?:agents|gemini)(?:[\\/]agents)?$/i, '');
          if (root !== uri) return root;
        }
      }
    } catch {}
    return '';
  }

  const ATTR = 'data-agyt-file-context-hint';
  function publishHint(event) {
    if (!event.isTrusted || !document.getElementById('agy-toolkit-file-menu-css')) return;
    const element = event.target?.nodeType === 1 ? event.target : event.target?.parentElement;
    if (!element) return;
    const root = document.documentElement;
    root.setAttribute(ATTR, JSON.stringify({
      eventTime: event.timeStamp,
      pill: readFiberFileHint(element.closest(FILE_PILL_SELECTOR)),
      file: readFiberFileHint(element, 10),
      workspace: readWorkspaceHint(),
    }));
    setTimeout(() => root.removeAttribute(ATTR), 0);
  }

  // 窗口捕获阶段早于隔离世界菜单在 document 上的监听。
  window.addEventListener('contextmenu', publishHint, true);
  window[KEY] = () => {
    window.removeEventListener('contextmenu', publishHint, true);
    delete window[KEY];
  };
})()
