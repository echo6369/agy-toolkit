function syncQuickPhrases(phrases, chinese) {
  const cardSelector = ".surface-composer-card";
  const editorSelector = '[contenteditable="true"][role="textbox"],[contenteditable="true"][aria-label="Message input"]';
  const rowSelector = "[data-agyt-quick-phrases]";
  const signature = JSON.stringify(["popover-v1", chinese, phrases]);
  const styleId = "agy-toolkit-quick-phrase-style";
  if (!phrases?.length) {
    document.querySelectorAll(rowSelector).forEach(row => row.remove());
    document.getElementById(styleId)?.remove();
    return;
  }
  let style = document.getElementById(styleId);
  if (style?.dataset.layout !== "popover-v1") {
    style?.remove();
    style = document.createElement("style");
    style.id = styleId;
    style.dataset.layout = "popover-v1";
    style.textContent = `
      [data-agyt-quick-phrases] {display:inline-flex;align-items:center;flex:0 0 auto;margin-inline:4px}
      .agyt-phrase-trigger {display:inline-flex;align-items:center;gap:4px;white-space:nowrap;border:1px solid color-mix(in srgb,currentColor 16%,transparent);border-radius:999px;background:transparent;color:inherit;opacity:.78;font:inherit;font-size:12px;line-height:19px;padding:0 7px;cursor:pointer}
      .agyt-phrase-trigger:hover,.agyt-phrase-trigger[aria-expanded=true] {opacity:1;background:color-mix(in srgb,currentColor 9%,transparent)}
      .agyt-phrase-panel {--menu-width:min(260px,calc(100vw - 16px));box-sizing:border-box;position:fixed;inset:auto;margin:0;left:clamp(8px,anchor(left),calc(100vw - var(--menu-width) - 8px));bottom:calc(anchor(top) + 7px);width:var(--menu-width);max-height:min(320px,var(--phrase-space));overflow:auto;overscroll-behavior:contain;padding:6px;background:#15161c;color:#e5e5ec;border:1px solid #36363e;border-radius:12px;box-shadow:0 10px 32px #0005;font:inherit}
      .agyt-phrase-panel[data-below] {bottom:auto;top:calc(anchor(bottom) + 7px)}
      .agyt-phrase-panel header {font-size:12px;font-weight:600;color:#a7a8b2;padding:4px 8px 6px;border-bottom:1px solid #ffffff12;margin-bottom:3px}
      .agyt-phrase-panel button {width:100%;display:block;text-align:start;background:transparent;border:0;color:inherit;border-radius:6px;padding:6px 8px;font:inherit;font-size:13px;line-height:1.45;overflow-wrap:anywhere;cursor:pointer}
      .agyt-phrase-panel button:hover,.agyt-phrase-panel button:focus-visible {background:#ffffff0e}
    `;
    document.head.append(style);
  }
  for (const card of document.querySelectorAll(cardSelector)) {
    const old = card.querySelector(rowSelector);
    const footer = card.querySelector(".agy-composer-footer");
    const host = footer?.firstElementChild;
    if (!host || !card.querySelector(editorSelector)) { old?.remove(); continue; }
    if (old?.dataset.phraseSignature === signature && old.parentElement === host) {
      const dock = host.querySelector("#agy-toolkit-footer-dock");
      if (dock && old.compareDocumentPosition(dock) & Node.DOCUMENT_POSITION_FOLLOWING) {
        host.append(old);
      }
      continue;
    }
    old?.remove();
    const row = document.createElement("div");
    row.dataset.agytQuickPhrases = "";
    row.dataset.agytNoTr = "1";
    row.dataset.phraseSignature = signature;
    const label = chinese ? "快捷语" : "Quick phrases";
    const trigger = document.createElement("button");
    trigger.type = "button";
    trigger.className = "agyt-phrase-trigger";
    trigger.textContent = label;
    const arrow = document.createElement("span");
    arrow.setAttribute("aria-hidden", "true");
    arrow.textContent = "⌃";
    trigger.append(arrow);
    const panel = document.createElement("div");
    panel.id = "agyt-phrases-" + crypto.randomUUID();
    panel.className = "agyt-phrase-panel";
    panel.popover = "auto";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", label);
    trigger.setAttribute("aria-haspopup", "dialog");
    trigger.setAttribute("aria-expanded", "false");
    trigger.setAttribute("aria-controls", panel.id);
    trigger.popoverTargetElement = panel;
    trigger.style.anchorName = "--" + panel.id;
    panel.style.positionAnchor = "--" + panel.id;
    panel.addEventListener("beforetoggle", event => {
      const opening = event.newState === "open";
      trigger.setAttribute("aria-expanded", String(opening));
      if (opening) {
        const rect = trigger.getBoundingClientRect();
        const below = rect.top < 330 && rect.top < innerHeight - rect.bottom;
        panel.toggleAttribute("data-below", below);
        panel.style.setProperty("--phrase-space", Math.max(0, (below ? innerHeight - rect.bottom : rect.top) - 15) + "px");
      }
    });
    const heading = document.createElement("header");
    heading.textContent = label;
    panel.append(heading);
    row.append(trigger, panel);
    row.addEventListener("click", e => e.stopPropagation());
    for (const text of phrases) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = text;
      button.addEventListener("click", () => {
        const input = card.querySelector(editorSelector);
        if (!input || input.getAttribute("aria-disabled") === "true") return;
        panel.hidePopover();
        const previous = input.innerText || "";
        input.focus();
        const range = document.createRange();
        range.selectNodeContents(input);
        range.collapse(false);
        const selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        const lex = input.__lexicalEditor;
        const value = (previous.trim() && !/\s$/.test(previous) ? " " : "") + text;
        // Browser editing preserves Lexical's input events, draft state and undo history.
        if (!document.execCommand("insertText", false, value) && lex?._commands) {
          const insert = [...lex._commands.keys()].find(c => c.type === "CONTROLLED_TEXT_INSERTION_COMMAND");
          if (insert) lex.dispatchCommand(insert, value);
        }
      });
      panel.append(button);
    }
    host.append(row);
  }
}
