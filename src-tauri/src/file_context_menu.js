(() => {
  const KEY = '__agyToolkitFileMenu';
  if (window[KEY] && typeof window[KEY].destroy === 'function') {
    try { window[KEY].destroy(); } catch {}
  }

  const STYLE_ID = 'agy-toolkit-file-menu-css';
  const MENU_ID = 'agy-toolkit-file-menu';
  const SUBMENU_ID = 'agy-toolkit-file-submenu';
  const TOAST_ID = 'agy-toolkit-file-toast';

  const KNOWN_EXTS = new Set([
    'js', 'mjs', 'cjs', 'jsx', 'ts', 'mts', 'cts', 'tsx',
    'json', 'jsonc', 'yaml', 'yml', 'toml', 'ini', 'env', 'conf', 'cfg',
    'md', 'mdx', 'txt', 'log', 'rst', 'csv', 'tsv', 'jsonl',
    'html', 'htm', 'css', 'scss', 'less', 'vue', 'svelte', 'xml', 'svg',
    'py', 'pyw', 'ipynb', 'rb', 'go', 'rs', 'java', 'kt', 'kts', 'swift',
    'c', 'h', 'cpp', 'hpp', 'cc', 'cs', 'php', 'lua', 'r', 'dart', 'zig',
    'sh', 'bash', 'zsh', 'ps1', 'bat', 'cmd', 'sql', 'graphql', 'proto',
    'pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx',
    'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'ico', 'avif',
    'mp4', 'webm', 'mov', 'mkv', 'mp3', 'wav', 'ogg', 'flac',
    'zip', 'tar', 'gz', '7z', 'rar', 'exe', 'msi', 'dll', 'db', 'sqlite',
    'lock', 'gradle', 'properties', 'dockerfile',
  ]);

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

  const CODE_HEADER_SELECTOR = [
    '[data-testid*="code-block-header"]',
    '[data-testid*="code-header"]',
    '.code-block-header',
    '[data-code-file]',
  ].join(', ');

  const state = {
    enabled: false,
    apps: [],
    actionSeq: 1,
    pendingActions: new Map(),
    menuEl: null,
    submenuEl: null,
    subCloseTimer: null,
    toastEl: null,
    toastTimer: null,
    cachedWsRoot: '',
    lastHref: location.href,
  };

  // ── 样式注入（Codex 质感暗色毛玻璃右键菜单 + 级联子菜单） ──
  const styleEl = document.createElement('style');
  styleEl.id = STYLE_ID;
  styleEl.textContent = `
    #${MENU_ID}, #${SUBMENU_ID} {
      position: fixed;
      z-index: 2147483642;
      min-width: 214px;
      max-width: 300px;
      padding: 5px;
      border-radius: 10px;
      background: rgba(24, 26, 31, 0.96);
      backdrop-filter: blur(18px) saturate(150%);
      -webkit-backdrop-filter: blur(18px) saturate(150%);
      border: 1px solid rgba(255, 255, 255, 0.11);
      box-shadow: 0 16px 40px rgba(0, 0, 0, 0.56), inset 0 1px 0 rgba(255, 255, 255, 0.06);
      color: rgba(238, 241, 248, 0.94);
      font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      font-size: 12.5px;
      line-height: 1.35;
      user-select: none;
      outline: none;
      animation: agytMenuIn 110ms ease-out;
    }
    #${SUBMENU_ID} {
      z-index: 2147483643;
      min-width: 196px;
      max-height: 74vh;
      overflow-y: auto;
    }
    @keyframes agytMenuIn {
      from { opacity: 0; transform: scale(0.97) translateY(-2px); }
      to { opacity: 1; transform: scale(1) translateY(0); }
    }
    .agyt-fm-head {
      padding: 4px 9px 6px;
      margin-bottom: 4px;
      font-size: 11px;
      color: rgba(156, 166, 186, 0.86);
      border-bottom: 1px solid rgba(255, 255, 255, 0.08);
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    }
    .agyt-fm-sep {
      height: 1px;
      margin: 5px 6px;
      background: rgba(255, 255, 255, 0.09);
    }
    .agyt-fm-item {
      display: flex;
      align-items: center;
      gap: 9px;
      width: 100%;
      padding: 6.5px 9px;
      border: 0;
      border-radius: 6px;
      background: transparent;
      color: inherit;
      font: inherit;
      text-align: left;
      cursor: pointer;
      transition: background 90ms ease;
    }
    .agyt-fm-item:hover, .agyt-fm-item.is-active {
      background: rgba(255, 255, 255, 0.11);
      color: #ffffff;
    }
    .agyt-fm-icon {
      width: 16px;
      height: 16px;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      flex-shrink: 0;
      opacity: 0.92;
    }
    .agyt-fm-label {
      flex: 1 1 auto;
      min-width: 0;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .agyt-fm-chev {
      opacity: 0.58;
      flex-shrink: 0;
      display: inline-flex;
      align-items: center;
    }
    #${TOAST_ID} {
      position: fixed;
      left: 50%;
      bottom: 24px;
      transform: translateX(-50%) translateY(8px);
      z-index: 2147483645;
      padding: 7px 14px;
      border-radius: 999px;
      background: rgba(22, 25, 32, 0.94);
      border: 1px solid rgba(255, 255, 255, 0.14);
      box-shadow: 0 10px 28px rgba(0, 0, 0, 0.48);
      color: rgba(240, 244, 252, 0.96);
      font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      font-size: 12px;
      pointer-events: none;
      opacity: 0;
      transition: opacity 150ms ease, transform 150ms ease;
    }
    #${TOAST_ID}.show {
      opacity: 1;
      transform: translateX(-50%) translateY(0);
    }
    #${TOAST_ID}.is-err {
      border-color: rgba(248, 113, 113, 0.55);
      color: #fecaca;
    }
  `;

  function ensureStyle() {
    if (!document.getElementById(STYLE_ID)) {
      document.head.appendChild(styleEl);
    }
  }

  function showToast(msg, isErr) {
    if (!msg) return;
    ensureStyle();
    if (!state.toastEl || !state.toastEl.isConnected) {
      const t = document.createElement('div');
      t.id = TOAST_ID;
      t.setAttribute('data-agyt-no-tr', '1');
      document.body.appendChild(t);
      state.toastEl = t;
    }
    state.toastEl.textContent = msg;
    state.toastEl.classList.toggle('is-err', !!isErr);
    state.toastEl.classList.add('show');
    if (state.toastTimer) clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => {
      if (state.toastEl) state.toastEl.classList.remove('show');
    }, isErr ? 3200 : 2100);
  }

  // ── 矢量图标工具（纯 DOM 构建，零 innerHTML） ──
  const SVG_NS = 'http://www.w3.org/2000/svg';
  function svgEl(viewBox, children) {
    const s = document.createElementNS(SVG_NS, 'svg');
    s.setAttribute('width', '15');
    s.setAttribute('height', '15');
    s.setAttribute('viewBox', viewBox);
    s.setAttribute('fill', 'none');
    for (const [tag, attrs] of children) {
      const c = document.createElementNS(SVG_NS, tag);
      for (const [k, v] of Object.entries(attrs)) c.setAttribute(k, String(v));
      s.appendChild(c);
    }
    return s;
  }

  function badgeIcon(bg, fg, label) {
    const s = document.createElementNS(SVG_NS, 'svg');
    s.setAttribute('width', '15');
    s.setAttribute('height', '15');
    s.setAttribute('viewBox', '0 0 16 16');
    const r = document.createElementNS(SVG_NS, 'rect');
    r.setAttribute('x', '1');
    r.setAttribute('y', '1');
    r.setAttribute('width', '14');
    r.setAttribute('height', '14');
    r.setAttribute('rx', '3.5');
    r.setAttribute('fill', bg);
    const t = document.createElementNS(SVG_NS, 'text');
    t.setAttribute('x', '8');
    t.setAttribute('y', '11');
    t.setAttribute('text-anchor', 'middle');
    t.setAttribute('font-size', label.length > 1 ? '6.8' : '8.5');
    t.setAttribute('font-weight', '700');
    t.setAttribute('font-family', 'system-ui, sans-serif');
    t.setAttribute('fill', fg);
    t.textContent = label;
    s.append(r, t);
    return s;
  }

  function makeIcon(name) {
    switch (name) {
      case 'explorer':
        return svgEl('0 0 16 16', [
          ['path', { d: 'M1.8 4.2A1.4 1.4 0 0 1 3.2 2.8h3.1l1.4 1.4h5.1a1.4 1.4 0 0 1 1.4 1.4v6.2a1.4 1.4 0 0 1-1.4 1.4H3.2a1.4 1.4 0 0 1-1.4-1.4V4.2z', fill: '#eab308', stroke: '#ca8a04', 'stroke-width': '0.7' }],
        ]);
      case 'open-file':
        return svgEl('0 0 16 16', [
          ['path', { d: 'M4 2.2h5.2L12.8 5.8v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-10.6a1 1 0 0 1 1-1z', stroke: 'currentColor', 'stroke-width': '1.25', 'stroke-linejoin': 'round' }],
          ['path', { d: 'M9 2.4v3.6h3.6', stroke: 'currentColor', 'stroke-width': '1.2', 'stroke-linejoin': 'round' }],
        ]);
      case 'open-with':
        return svgEl('0 0 16 16', [
          ['rect', { x: '2.2', y: '2.6', width: '11.6', height: '10.8', rx: '2', stroke: 'currentColor', 'stroke-width': '1.2' }],
          ['path', { d: 'M2.4 5.8h11.2', stroke: 'currentColor', 'stroke-width': '1.1' }],
          ['path', { d: 'M6.8 9.2l2.6-2.6M9.4 6.6H7.2M9.4 6.6v2.2', stroke: 'currentColor', 'stroke-width': '1.2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }],
        ]);
      case 'antigravity':
        return badgeIcon('#3b82f6', '#ffffff', 'A');
      case 'default':
        return svgEl('0 0 16 16', [
          ['rect', { x: '2', y: '2.5', width: '12', height: '11', rx: '2', fill: '#2563eb', opacity: '0.9' }],
          ['path', { d: 'M2 5.4h12', stroke: '#93c5fd', 'stroke-width': '1' }],
          ['circle', { cx: '4.5', cy: '4', r: '0.7', fill: '#fde047' }],
          ['circle', { cx: '6.8', cy: '4', r: '0.7', fill: '#4ade80' }],
        ]);
      case 'terminal':
        return svgEl('0 0 16 16', [
          ['rect', { x: '1.5', y: '2.2', width: '13', height: '11.6', rx: '2.2', fill: '#1f2937', stroke: '#6b7280', 'stroke-width': '0.9' }],
          ['path', { d: 'M4.5 6.2L7 8.2 4.5 10.2M8.2 10.2h3.2', stroke: '#e5e7eb', 'stroke-width': '1.3', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }],
        ]);
      case 'git-bash':
        return badgeIcon('#ea580c', '#ffffff', 'G$');
      case 'wsl':
        return badgeIcon('#7c3aed', '#ffffff', '🐧');
      case 'vscode':
        return badgeIcon('#007acc', '#ffffff', 'VS');
      case 'cursor':
        return badgeIcon('#111827', '#f9fafb', 'Cu');
      case 'idea':
        return badgeIcon('#db2777', '#ffffff', 'IJ');
      case 'pycharm':
        return badgeIcon('#16a34a', '#ffffff', 'PC');
      case 'jetbrains':
        return badgeIcon('#d97706', '#ffffff', 'JB');
      case 'notepad':
        return badgeIcon('#0284c7', '#ffffff', 'N');
      case 'editor':
      case 'code':
        return badgeIcon('#475569', '#f8fafc', '{}');
      case 'custom':
        return badgeIcon('#0d9488', '#ffffff', '★');
      case 'more':
        return svgEl('0 0 16 16', [
          ['circle', { cx: '3.8', cy: '8', r: '1.3', fill: 'currentColor' }],
          ['circle', { cx: '8', cy: '8', r: '1.3', fill: 'currentColor' }],
          ['circle', { cx: '12.2', cy: '8', r: '1.3', fill: 'currentColor' }],
        ]);
      case 'save':
        return svgEl('0 0 16 16', [
          ['path', { d: 'M3 2.5h8.2L13.5 4.8V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z', stroke: 'currentColor', 'stroke-width': '1.2', 'stroke-linejoin': 'round' }],
          ['path', { d: 'M5 2.5v3.5h5V2.5M5 13.5V9h6v4.5', stroke: 'currentColor', 'stroke-width': '1.1' }],
        ]);
      case 'copy':
        return svgEl('0 0 16 16', [
          ['rect', { x: '5.2', y: '5.2', width: '8', height: '8.5', rx: '1.4', stroke: 'currentColor', 'stroke-width': '1.2' }],
          ['path', { d: 'M3.2 10.6V3.6A1.4 1.4 0 0 1 4.6 2.2h6.2', stroke: 'currentColor', 'stroke-width': '1.2', 'stroke-linecap': 'round' }],
        ]);
      default:
        return svgEl('0 0 16 16', [
          ['circle', { cx: '8', cy: '8', r: '5', stroke: 'currentColor', 'stroke-width': '1.2' }],
        ]);
    }
  }

  function makeChevron() {
    return svgEl('0 0 16 16', [
      ['path', { d: 'M6 4l4 4-4 4', stroke: 'currentColor', 'stroke-width': '1.5', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }],
    ]);
  }

  // ── 路径解析与 React Fiber 提取 ──
  function splitPathAndLineRange(rawInput) {
    let str = String(rawInput || '').trim();
    if (!str) return { pathPart: '', lineStart: null, lineEnd: null };
    let lineStart = null;
    let lineEnd = null;
    const hashMatch = /#L(\d+)(?:-L?(\d+))?$/i.exec(str);
    if (hashMatch) {
      lineStart = parseInt(hashMatch[1], 10);
      lineEnd = hashMatch[2] ? parseInt(hashMatch[2], 10) : null;
      str = str.slice(0, hashMatch.index);
    } else {
      const colonMatch = /:(\d+)(?:(?:-(\d+))|(?::\d+))?$/.exec(str);
      if (colonMatch && colonMatch.index > 2) {
        lineStart = parseInt(colonMatch[1], 10);
        lineEnd = colonMatch[2] ? parseInt(colonMatch[2], 10) : null;
        str = str.slice(0, colonMatch.index);
      }
    }
    return { pathPart: str, lineStart, lineEnd };
  }

  function parseFileUriToPath(rawUriOrPath) {
    let input = String(rawUriOrPath || '').trim();
    if (!input) return { filePath: '', lineStart: null, lineEnd: null };
    if (/^antigravity-ide:\/\/file/i.test(input)) {
      input = 'file://' + input.replace(/^antigravity-ide:\/\/file/i, '');
    } else if (/^vscode-file:\/\/vscode-app/i.test(input)) {
      input = 'file://' + input.replace(/^vscode-file:\/\/vscode-app/i, '');
    }
    const pre = splitPathAndLineRange(input);
    let pathStr = pre.pathPart;
    if (/^file:\/\//i.test(pathStr)) {
      let rest = pathStr.replace(/^file:\/\//i, '');
      if (/^localhost\//i.test(rest)) rest = rest.slice('localhost'.length);
      try { rest = decodeURIComponent(rest); } catch {}
      if (/^\/[A-Za-z]:[\\/]/.test(rest)) rest = rest.slice(1).replace(/\//g, '\\');
      else if (/^[A-Za-z]:[\\/]/.test(rest)) rest = rest.replace(/\//g, '\\');
      pathStr = rest;
    } else {
      try {
        if (/%[0-9A-Fa-f]{2}/.test(pathStr)) pathStr = decodeURIComponent(pathStr);
      } catch {}
    }
    const post = splitPathAndLineRange(pathStr);
    return {
      filePath: post.pathPart || pathStr,
      lineStart: pre.lineStart || post.lineStart || null,
      lineEnd: pre.lineEnd || post.lineEnd || null,
    };
  }

  function getFileExt(p) {
    const clean = String(splitPathAndLineRange(p).pathPart || '').split(/[?#]/)[0];
    const base = clean.split(/[\\/]/).pop() || '';
    const dot = base.lastIndexOf('.');
    if (dot <= 0 || dot === base.length - 1) {
      return base.toLowerCase() === 'dockerfile' ? 'dockerfile' : '';
    }
    return base.slice(dot + 1).toLowerCase();
  }

  function getBaseName(p) {
    const clean = String(splitPathAndLineRange(p).pathPart || '').replace(/[\\/]+$/, '');
    const parts = clean.split(/[\\/]/);
    return parts[parts.length - 1] || clean;
  }

  function normalizeSlashes(p) {
    return String(p || '').replace(/\\/g, '/').replace(/\/+/g, '/');
  }

  function computeRelativePath(absPath, wsRoot) {
    if (!absPath || !wsRoot) return '';
    const normF = normalizeSlashes(absPath);
    const normR = normalizeSlashes(wsRoot).replace(/\/$/, '');
    if (!normR) return '';
    if (normF.toLowerCase().startsWith(normR.toLowerCase() + '/')) {
      return normF.slice(normR.length + 1);
    }
    return '';
  }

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

  function discoverWorkspaceRoot() {
    if (location.href !== state.lastHref) {
      state.lastHref = location.href;
      state.cachedWsRoot = '';
    }
    if (state.cachedWsRoot) return state.cachedWsRoot;
    try {
      const urlObj = new URL(location.href);
      const proj = urlObj.searchParams.get('project') || urlObj.searchParams.get('workspace') || '';
      if (proj && (proj.startsWith('file://') || /^[A-Za-z]:[\\/]/.test(proj) || proj.startsWith('/'))) {
        const parsed = parseFileUriToPath(proj).filePath;
        if (parsed) {
          state.cachedWsRoot = parsed;
          return parsed;
        }
      }
    } catch {}
    try {
      const composer = document.querySelector('[data-testid="agent-input-box"]') || document.querySelector('[contenteditable="true"][aria-label="Message input"]');
      if (composer) {
        const fk = Object.keys(composer).find((k) => k.startsWith('__reactFiber'));
        let cur = fk ? composer[fk] : null;
        for (let i = 0; i < 10 && cur; i++, cur = cur.return) {
          const wsScripts = cur.memoizedProps?.agentScripts?.workspaceScriptsDir;
          if (typeof wsScripts === 'string' && wsScripts.startsWith('file://')) {
            const decoded = parseFileUriToPath(wsScripts).filePath;
            const trimmed = decoded.replace(/[\\/]\.(?:agents|gemini)(?:[\\/]agents)?$/i, '');
            if (trimmed && trimmed !== decoded) {
              state.cachedWsRoot = trimmed;
              return trimmed;
            }
          }
        }
      }
    } catch {}
    return '';
  }

  function looksLikeFilePathString(raw) {
    const s = String(raw || '').trim().replace(/^['"`@]+|['"`]+$/g, '');
    if (!s || s.length < 3 || s.length > 420 || /\r|\n/.test(s)) return null;
    if (/^https?:\/\//i.test(s)) return null;
    if (/^(?:file|vscode-file|antigravity-ide):\/\//i.test(s)) {
      const parsed = parseFileUriToPath(s);
      return parsed.filePath ? parsed : null;
    }
    // Windows 绝对路径（含盘符文件或文件夹，支持少量空格）
    if (/^[A-Za-z]:[\\/][^<>"|?*]+$/.test(s)) {
      const parsed = splitPathAndLineRange(s);
      return { filePath: parsed.pathPart, lineStart: parsed.lineStart, lineEnd: parsed.lineEnd };
    }
    // 无空格的相对路径（带常见后缀）
    if (!/\s/.test(s) && (s.includes('/') || s.includes('\\'))) {
      const parsed = splitPathAndLineRange(s);
      const ext = getFileExt(parsed.pathPart);
      if (ext && KNOWN_EXTS.has(ext)) {
        return { filePath: parsed.pathPart, lineStart: parsed.lineStart, lineEnd: parsed.lineEnd };
      }
    }
    return null;
  }

  function hitTestTextPathAtPoint(clientX, clientY) {
    try {
      let node = null;
      let offset = 0;
      if (typeof document.caretRangeFromPoint === 'function') {
        const r = document.caretRangeFromPoint(clientX, clientY);
        if (r && r.startContainer) {
          node = r.startContainer;
          offset = r.startOffset;
        }
      } else if (typeof document.caretPositionFromPoint === 'function') {
        const p = document.caretPositionFromPoint(clientX, clientY);
        if (p && p.offsetNode) {
          node = p.offsetNode;
          offset = p.offset;
        }
      }
      if (!node || node.nodeType !== 3) return null;
      const text = node.nodeValue || '';
      if (text.length < 4 || text.length > 8000) return null;
      const re = /([A-Za-z]:[\\/](?:[^\\/\s<>"'|?*:\r\n]+[\\/])*[^\\/\s<>"'|?*:\r\n]+(?:\.[A-Za-z0-9]{1,8})?(?:#L\d+(?:-L?\d+)?|:\d+(?::\d+)?)?|(?<![A-Za-z0-9_@:/.-])(?:\.{1,2}\/|\/(?![/\s])|[A-Za-z0-9_.-]+\/)(?:[A-Za-z0-9_.-]+\/)*[A-Za-z0-9_.-]+\.[A-Za-z0-9]{1,8}(?:#L\d+(?:-L?\d+)?|:\d+(?::\d+)?)?)/g;
      let m;
      while ((m = re.exec(text)) !== null) {
        const start = m.index;
        const end = start + m[0].length;
        if (offset >= start && offset <= end) {
          const cleaned = m[0].replace(/[.,;:!?。，；：！？、）】》"'`]+$/, '');
          const parsed = looksLikeFilePathString(cleaned);
          if (parsed) {
            return {
              filePath: parsed.filePath,
              lineStart: parsed.lineStart,
              lineEnd: parsed.lineEnd,
              element: node.parentElement,
              nativeClickable: false,
            };
          }
        }
      }
    } catch {}
    return null;
  }

  function extractFileTarget(startNode, clientX, clientY, selectedText) {
    const el = startNode && startNode.nodeType === 1 ? startNode : startNode?.parentElement;
    if (!el) return null;
    if (el.closest(`#${MENU_ID}, #${SUBMENU_ID}, [contenteditable="true"], textarea, input`)) return null;

    // 跳过普通 http/https 外链
    const anyAnchor = el.closest('a[href]');
    if (anyAnchor) {
      const href = String(anyAnchor.getAttribute('href') || '').trim();
      if (/^https?:\/\//i.test(href)) return null;
    }

    // 1. 原生文件胶囊 / 产物卡片 / file:// 链接 / Diff 行
    const pill = el.closest(FILE_PILL_SELECTOR);
    if (pill) {
      let rawRef =
        pill.getAttribute('data-uri') ||
        pill.getAttribute('data-file-uri') ||
        pill.getAttribute('data-file-path') ||
        pill.getAttribute('href') ||
        '';
      if (!rawRef || rawRef === '#') {
        const title = pill.getAttribute('title') || '';
        if (title.startsWith('file://') || /^[A-Za-z]:[\\/]/.test(title) || title.startsWith('/')) {
          rawRef = title;
        }
      }
      if (!rawRef) {
        const nested = pill.querySelector('[data-uri], a[href^="file:"], [title]');
        if (nested) {
          rawRef = nested.getAttribute('data-uri') || nested.getAttribute('href') || nested.getAttribute('title') || '';
        }
      }
      if (!rawRef) rawRef = readFiberFileHint(pill);
      if (rawRef && !/^https?:\/\//i.test(rawRef)) {
        const parsed = parseFileUriToPath(rawRef);
        if (parsed.filePath) {
          let lineStart = parsed.lineStart;
          let lineEnd = parsed.lineEnd;
          const labelText = (pill.textContent || '').trim();
          if (!lineStart && labelText) {
            const lm = /\bline\s*(\d+)/i.exec(labelText);
            if (lm) lineStart = parseInt(lm[1], 10);
          }
          return {
            filePath: parsed.filePath,
            rawUri: rawRef.startsWith('file://') ? rawRef : '',
            lineStart,
            lineEnd,
            element: pill,
            nativeClickable: true,
          };
        }
      }
    }

    // 2. 代码块头部文件名
    const codeHeader = el.closest(CODE_HEADER_SELECTOR);
    if (codeHeader && el.tagName !== 'BUTTON') {
      const raw = codeHeader.getAttribute('data-code-file') || codeHeader.getAttribute('data-file-path') || (el.textContent || '').trim();
      const parsed = looksLikeFilePathString(raw);
      if (parsed) {
        return { ...parsed, element: codeHeader, nativeClickable: false };
      }
    }

    // 3. 行内 <code> 或思考译文中的代码芯片
    const codeEl = el.closest('code');
    if (codeEl && !codeEl.closest('pre')) {
      const parsed = looksLikeFilePathString(codeEl.textContent || '');
      if (parsed) {
        return { ...parsed, element: codeEl, nativeClickable: false };
      }
    }

    // 4. 选中文本本身是文件路径
    if (selectedText) {
      const parsedSel = looksLikeFilePathString(selectedText);
      if (parsedSel) {
        return { ...parsedSel, element: el, nativeClickable: false };
      }
    }

    // 5. 直接尝试向上读取 React Fiber（兜底侧边栏文件列表、自定义文件按钮等）
    const fiberHint = readFiberFileHint(el, 10);
    if (fiberHint && !/^https?:\/\//i.test(fiberHint)) {
      const parsed = parseFileUriToPath(fiberHint);
      if (parsed.filePath) {
        return {
          filePath: parsed.filePath,
          rawUri: fiberHint.startsWith('file://') ? fiberHint : '',
          lineStart: parsed.lineStart,
          lineEnd: parsed.lineEnd,
          element: el,
          nativeClickable: !!el.closest('a, button, [role="button"]'),
        };
      }
    }

    // 6. 正文光标下的裸路径
    return hitTestTextPathAtPoint(clientX, clientY);
  }

  // ── 剪贴板与 Rust CDP 通道调用 ──
  async function copyText(str) {
    const val = String(str ?? '');
    if (!val) return false;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(val);
        return true;
      }
    } catch {}
    try {
      const ta = document.createElement('textarea');
      ta.value = val;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand('copy');
      ta.remove();
      return ok;
    } catch {
      return false;
    }
  }

  function invokeNativeFileAction(action, meta, extra = {}) {
    return new Promise((resolve) => {
      const wsHint = discoverWorkspaceRoot();
      if (typeof window.__agyToolkitFileAction !== 'function') {
        // 兜底：若宿主暴露 electronNative，至少支持 reveal
        if (action === 'reveal' && window.electronNative && typeof window.electronNative.revealInFilePicker === 'function') {
          try {
            window.electronNative.revealInFilePicker(meta.rawUri || meta.filePath);
            showToast('已在文件资源管理器中打开', false);
            resolve({ ok: true });
            return;
          } catch {}
        }
        showToast('正在连接 AGY 工具箱本地通道，请稍后再试', true);
        resolve({ ok: false, error: 'bridge_not_ready' });
        return;
      }
      const id = state.actionSeq++;
      const timer = setTimeout(() => {
        state.pendingActions.delete(id);
        resolve({ ok: false, error: '操作响应超时' });
      }, 8000);
      state.pendingActions.set(id, { resolve, timer });
      try {
        window.__agyToolkitFileAction(JSON.stringify({
          id,
          action,
          path: meta.filePath,
          workspaceHint: wsHint || null,
          lineStart: meta.lineStart || null,
          ...extra,
        }));
      } catch (e) {
        clearTimeout(timer);
        state.pendingActions.delete(id);
        showToast('发送本地打开指令失败', true);
        resolve({ ok: false, error: String(e) });
      }
    });
  }

  // ── 菜单构建与定位 ──
  function closeSubmenu() {
    if (state.subCloseTimer) {
      clearTimeout(state.subCloseTimer);
      state.subCloseTimer = null;
    }
    if (state.submenuEl) {
      state.submenuEl.remove();
      state.submenuEl = null;
    }
    if (state.menuEl) {
      state.menuEl.querySelectorAll('.agyt-fm-item.is-active').forEach((b) => b.classList.remove('is-active'));
    }
  }

  function closeMenus() {
    closeSubmenu();
    if (state.menuEl) {
      state.menuEl.remove();
      state.menuEl = null;
    }
  }

  function scheduleSubmenuClose() {
    if (state.subCloseTimer) clearTimeout(state.subCloseTimer);
    state.subCloseTimer = setTimeout(() => closeSubmenu(), 180);
  }

  function cancelSubmenuClose() {
    if (state.subCloseTimer) {
      clearTimeout(state.subCloseTimer);
      state.subCloseTimer = null;
    }
  }

  function createMenuItem({ icon, label, hasSubmenu, onClick, onMouseEnter, onMouseLeave }) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'agyt-fm-item';
    btn.setAttribute('role', 'menuitem');

    const ic = document.createElement('span');
    ic.className = 'agyt-fm-icon';
    if (icon) ic.appendChild(makeIcon(icon));

    const lbl = document.createElement('span');
    lbl.className = 'agyt-fm-label';
    lbl.textContent = label;

    btn.append(ic, lbl);
    if (hasSubmenu) {
      const ch = document.createElement('span');
      ch.className = 'agyt-fm-chev';
      ch.appendChild(makeChevron());
      btn.appendChild(ch);
    }
    if (onClick) {
      btn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        onClick(e);
      });
    }
    if (onMouseEnter) btn.addEventListener('mouseenter', onMouseEnter);
    if (onMouseLeave) btn.addEventListener('mouseleave', onMouseLeave);
    return btn;
  }

  function openSubmenuForRow(anchorBtn, meta) {
    cancelSubmenuClose();
    closeSubmenu();
    anchorBtn.classList.add('is-active');

    const sub = document.createElement('div');
    sub.id = SUBMENU_ID;
    sub.setAttribute('role', 'menu');
    sub.setAttribute('data-agyt-no-tr', '1');

    const apps = Array.isArray(state.apps) && state.apps.length > 0
      ? state.apps
      : [
          { id: 'default', name: '默认应用', icon: 'default' },
          { id: 'explorer', name: '文件资源管理器', icon: 'explorer' },
          { id: 'open-with-dialog', name: '选择其他应用...', icon: 'more' },
        ];

    for (let i = 0; i < apps.length; i++) {
      const app = apps[i];
      if (app.id === 'open-with-dialog' && i > 0) {
        const sep = document.createElement('div');
        sep.className = 'agyt-fm-sep';
        sub.appendChild(sep);
      }
      sub.appendChild(createMenuItem({
        icon: app.icon || 'code',
        label: app.name,
        onClick: async () => {
          closeMenus();
          const res = await invokeNativeFileAction('openWith', meta, { appId: app.id });
          if (res.ok) showToast(res.message || `已使用 ${app.name} 打开`, false);
          else if (res.error !== 'bridge_not_ready') showToast(res.error || '打开失败', true);
        },
      }));
    }

    sub.addEventListener('mouseenter', cancelSubmenuClose);
    sub.addEventListener('mouseleave', scheduleSubmenuClose);

    document.body.appendChild(sub);
    state.submenuEl = sub;

    const ar = anchorBtn.getBoundingClientRect();
    const sr = sub.getBoundingClientRect();
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 800;

    let left = ar.right + 4;
    if (left + sr.width > vw - 8) {
      left = Math.max(8, ar.left - sr.width - 4);
    }
    let top = ar.top - 5;
    if (top + sr.height > vh - 8) {
      top = Math.max(8, vh - sr.height - 8);
    }
    sub.style.left = Math.round(left) + 'px';
    sub.style.top = Math.round(top) + 'px';
  }

  function openMainMenu(clientX, clientY, meta, selectedText) {
    ensureStyle();
    closeMenus();

    const menu = document.createElement('div');
    menu.id = MENU_ID;
    menu.setAttribute('role', 'menu');
    menu.setAttribute('data-agyt-no-tr', '1');

    const head = document.createElement('div');
    head.className = 'agyt-fm-head';
    head.textContent = getBaseName(meta.filePath) + (meta.lineStart ? `:${meta.lineStart}` : '');
    head.title = meta.filePath;
    menu.appendChild(head);

    // 1. 打开文件
    menu.appendChild(createMenuItem({
      icon: 'open-file',
      label: '打开文件',
      onMouseEnter: closeSubmenu,
      onClick: async () => {
        closeMenus();
        if (meta.nativeClickable && meta.element && typeof meta.element.click === 'function') {
          meta.element.click();
          return;
        }
        const res = await invokeNativeFileAction('openDefault', meta);
        if (res.ok) showToast(res.message || '已打开文件', false);
        else if (res.error !== 'bridge_not_ready') showToast(res.error || '打开失败', true);
      },
    }));

    // 2. 在文件管理器中打开
    menu.appendChild(createMenuItem({
      icon: 'explorer',
      label: '在文件管理器中打开',
      onMouseEnter: closeSubmenu,
      onClick: async () => {
        closeMenus();
        const res = await invokeNativeFileAction('reveal', meta);
        if (!res.ok && res.error !== 'bridge_not_ready') {
          showToast(res.error || '无法在文件管理器中打开', true);
        }
      },
    }));

    // 3. 打开方式 ›（级联子菜单）
    const openWithBtn = createMenuItem({
      icon: 'open-with',
      label: '打开方式',
      hasSubmenu: true,
      onMouseEnter: () => openSubmenuForRow(openWithBtn, meta),
      onMouseLeave: scheduleSubmenuClose,
      onClick: () => openSubmenuForRow(openWithBtn, meta),
    });
    menu.appendChild(openWithBtn);

    const sep = document.createElement('div');
    sep.className = 'agyt-fm-sep';
    menu.appendChild(sep);

    // 4. 另存为...
    menu.appendChild(createMenuItem({
      icon: 'save',
      label: '另存为...',
      onMouseEnter: closeSubmenu,
      onClick: async () => {
        closeMenus();
        const res = await invokeNativeFileAction('saveAs', meta);
        if (!res.ok && res.error !== 'bridge_not_ready') {
          showToast(res.error || '另存为失败', true);
        }
      },
    }));

    // 5. 复制路径
    menu.appendChild(createMenuItem({
      icon: 'copy',
      label: '复制路径',
      onMouseEnter: closeSubmenu,
      onClick: async () => {
        closeMenus();
        let targetPath = meta.filePath;
        if (!/^[A-Za-z]:[\\/]/.test(targetPath) && !targetPath.startsWith('/')) {
          const res = await invokeNativeFileAction('resolvePath', meta);
          if (res.ok && res.resolvedPath) targetPath = res.resolvedPath;
        }
        const ok = await copyText(targetPath);
        showToast(ok ? '已复制文件路径' : '复制失败', !ok);
      },
    }));

    // 6. 复制相对路径（位于当前工作区内时显示）
    const wsRoot = discoverWorkspaceRoot();
    const relPath = computeRelativePath(meta.filePath, wsRoot);
    if (relPath && relPath !== meta.filePath) {
      menu.appendChild(createMenuItem({
        icon: 'copy',
        label: '复制相对路径',
        onMouseEnter: closeSubmenu,
        onClick: async () => {
          closeMenus();
          const ok = await copyText(relPath);
          showToast(ok ? '已复制相对路径' : '复制失败', !ok);
        },
      }));
    }

    // 7. 复制文件内容
    menu.appendChild(createMenuItem({
      icon: 'copy',
      label: '复制文件内容',
      onMouseEnter: closeSubmenu,
      onClick: async () => {
        closeMenus();
        const res = await invokeNativeFileAction('copyContent', meta);
        if (res.ok && typeof res.content === 'string') {
          const ok = await copyText(res.content);
          showToast(ok ? '已复制文件内容' : '写入剪贴板失败', !ok);
        } else if (res.error !== 'bridge_not_ready') {
          showToast(res.error || '读取文件内容失败', true);
        }
      },
    }));

    // 8. 若当前同时划选了文本，保留复制选中文本选项
    if (selectedText && selectedText !== meta.filePath) {
      const sep2 = document.createElement('div');
      sep2.className = 'agyt-fm-sep';
      menu.appendChild(sep2);
      menu.appendChild(createMenuItem({
        icon: 'copy',
        label: '复制选中文本',
        onMouseEnter: closeSubmenu,
        onClick: async () => {
          closeMenus();
          const ok = await copyText(selectedText);
          showToast(ok ? '已复制选中文本' : '复制失败', !ok);
        },
      }));
    }

    document.body.appendChild(menu);
    state.menuEl = menu;

    const r = menu.getBoundingClientRect();
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 800;
    const left = Math.max(8, Math.min(clientX, vw - r.width - 8));
    const top = Math.max(8, Math.min(clientY, vh - r.height - 8));
    menu.style.left = Math.round(left) + 'px';
    menu.style.top = Math.round(top) + 'px';
  }

  // ── 全局事件监听 ──
  function onContextMenu(ev) {
    if (!state.enabled) return;
    let selectedText = '';
    try { selectedText = String(window.getSelection?.()?.toString?.() || '').trim(); } catch {}
    const meta = extractFileTarget(ev.target, ev.clientX, ev.clientY, selectedText);
    if (!meta) {
      closeMenus();
      return;
    }
    ev.preventDefault();
    ev.stopPropagation();
    openMainMenu(ev.clientX || 0, ev.clientY || 0, meta, selectedText);
  }

  function onMouseDown(ev) {
    if (!state.menuEl) return;
    const t = ev.target && ev.target.nodeType === 1 ? ev.target : ev.target?.parentElement;
    if (t && t.closest(`#${MENU_ID}, #${SUBMENU_ID}`)) return;
    closeMenus();
  }

  function onKeyDown(ev) {
    if (ev.key === 'Escape' && state.menuEl) {
      ev.preventDefault();
      ev.stopPropagation();
      closeMenus();
    }
  }

  function onBlurOrScroll(ev) {
    if (!state.menuEl) return;
    if (ev && ev.type === 'scroll' && ev.target && ev.target.id === SUBMENU_ID) return;
    closeMenus();
  }

  document.addEventListener('contextmenu', onContextMenu, true);
  document.addEventListener('mousedown', onMouseDown, true);
  document.addEventListener('keydown', onKeyDown, true);
  window.addEventListener('blur', onBlurOrScroll);
  window.addEventListener('scroll', onBlurOrScroll, true);

  window[KEY] = {
    sync(enabled, apps) {
      state.enabled = !!enabled;
      if (Array.isArray(apps)) state.apps = apps;
      if (!state.enabled) {
        closeMenus();
      } else {
        ensureStyle();
      }
      return true;
    },
    onActionResult(id, res) {
      const pending = state.pendingActions.get(id);
      if (pending) {
        clearTimeout(pending.timer);
        state.pendingActions.delete(id);
        pending.resolve(res || { ok: false, error: '空响应' });
      }
    },
    destroy() {
      closeMenus();
      document.removeEventListener('contextmenu', onContextMenu, true);
      document.removeEventListener('mousedown', onMouseDown, true);
      document.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('blur', onBlurOrScroll);
      window.removeEventListener('scroll', onBlurOrScroll, true);
      if (state.toastEl) state.toastEl.remove();
      if (styleEl.parentElement) styleEl.remove();
      delete window[KEY];
    },
  };
})();
