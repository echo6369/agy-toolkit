(() => {
  const VERSION = "xmas-prism-v16";
  const GLOBAL_KEY = "__agyToolkitChristmasTheme";

  if (window[GLOBAL_KEY] && window[GLOBAL_KEY].version === VERSION) {
    return;
  }
  if (window[GLOBAL_KEY] && typeof window[GLOBAL_KEY].destroy === "function") {
    try {
      window[GLOBAL_KEY].destroy();
    } catch {}
  }

  const STYLE_ID = "agy-toolkit-christmas-style";
  const CANVAS_ID = "agy-toolkit-christmas-snow";
  const AURORA_ID = "agy-toolkit-christmas-aurora";
  const STAGE_ID = "agy-toolkit-christmas-composer-stage";
  const HOME_ID = "agy-toolkit-christmas-home";
  const VIAL_ATTR = "data-agyt-xmas-vial";
  const INLINE_VIAL_ATTR = "data-agyt-xmas-inline-vial";
  const INLINE_METRIC_ATTR = "data-agyt-xmas-inline-metric";
  const VIAL_TIP_ID = "agy-toolkit-christmas-vial-tip";

  const COMPOSER_SELECTOR = ".surface-composer-card";
  const FOOTER_SELECTOR = ".agy-composer-footer";
  const EDITOR_SELECTOR =
    '[contenteditable="true"][role="textbox"],[contenteditable="true"][aria-label="Message input"]';
  const CANCEL_BTN_SELECTOR = 'button[data-testid="input-cancel-button"]';
  const CHAT_CONTENT_SELECTOR =
    '[data-testid="agent-response"],[data-testid="user-message"],[data-testid="turn-cards-container"]';

  const DEFAULT_CTX_LIMIT = 512000;

  const PRESETS = {
    aurora: {
      auroraTop:
        "radial-gradient(68% 120% at 18% -10%, rgba(45, 212, 191, 0.16), transparent 64%), radial-gradient(60% 110% at 84% -8%, rgba(251, 191, 36, 0.11), transparent 62%), radial-gradient(48% 90% at 52% -18%, rgba(16, 185, 129, 0.13), transparent 68%)",
      cardBg: "linear-gradient(155deg, rgba(16, 24, 30, 0.86), rgba(11, 16, 22, 0.92))",
      homeBg: "linear-gradient(150deg, rgba(13, 21, 28, 0.86), rgba(9, 14, 20, 0.9))",
      cardBorder: "rgba(148, 232, 214, 0.22)",
      cardFocusBorder: "rgba(251, 191, 36, 0.46)",
      cardGlow:
        "0 16px 40px rgba(3, 8, 14, 0.56), 0 0 0 1px rgba(52, 211, 153, 0.14), inset 0 1px 0 rgba(226, 248, 255, 0.18)",
      cardFocusGlow:
        "0 20px 48px rgba(3, 10, 16, 0.64), 0 0 26px rgba(52, 211, 153, 0.16), 0 0 0 1px rgba(251, 191, 36, 0.34), inset 0 1px 0 rgba(255, 250, 235, 0.26)",
      sheenColor: "rgba(167, 243, 208, 0.16)",
      accentPrimary: "#34d399",
      accentGold: "#fbbf24",
      accentIce: "#bae6fd",
      snowTop: "#f4fbff",
      snowMid: "#dbeeff",
      snowShadow: "rgba(103, 232, 249, 0.28)",
      frostStroke: "rgba(204, 240, 255, 0.52)",
      bulbs: ["#fff4d2", "#fb7185", "#fff7df", "#34d399", "#fff4d2", "#7dd3fc"],
      sendGlow: "rgba(52, 211, 153, 0.42)",
      heat: [
        "rgba(255, 255, 255, 0.055)",
        "rgba(52, 211, 153, 0.28)",
        "rgba(45, 212, 191, 0.52)",
        "rgba(52, 211, 153, 0.78)",
        "#fbbf24",
      ],
      bars: [
        "linear-gradient(90deg, #10b981, #34d399)",
        "linear-gradient(90deg, #06b6d4, #7dd3fc)",
        "linear-gradient(90deg, #f59e0b, #fde68a)",
        "linear-gradient(90deg, #f43f5e, #fda4af)",
      ],
    },
    fireside: {
      auroraTop:
        "radial-gradient(66% 120% at 20% -10%, rgba(244, 63, 94, 0.15), transparent 64%), radial-gradient(62% 110% at 82% -8%, rgba(245, 158, 11, 0.15), transparent 62%), radial-gradient(46% 90% at 50% -16%, rgba(251, 146, 60, 0.1), transparent 68%)",
      cardBg: "linear-gradient(155deg, rgba(28, 18, 20, 0.88), rgba(16, 12, 15, 0.93))",
      homeBg: "linear-gradient(150deg, rgba(26, 16, 19, 0.86), rgba(15, 10, 13, 0.91))",
      cardBorder: "rgba(251, 191, 36, 0.24)",
      cardFocusBorder: "rgba(251, 113, 133, 0.52)",
      cardGlow:
        "0 16px 40px rgba(12, 5, 8, 0.58), 0 0 0 1px rgba(251, 191, 36, 0.15), inset 0 1px 0 rgba(255, 236, 204, 0.18)",
      cardFocusGlow:
        "0 20px 48px rgba(14, 5, 8, 0.66), 0 0 28px rgba(244, 63, 94, 0.18), 0 0 0 1px rgba(251, 191, 36, 0.42), inset 0 1px 0 rgba(255, 242, 214, 0.28)",
      sheenColor: "rgba(253, 224, 71, 0.16)",
      accentPrimary: "#fb7185",
      accentGold: "#fbbf24",
      accentIce: "#fde68a",
      snowTop: "#fffaf5",
      snowMid: "#f5e9dc",
      snowShadow: "rgba(251, 191, 36, 0.28)",
      frostStroke: "rgba(255, 232, 205, 0.48)",
      bulbs: ["#fff3cc", "#f43f5e", "#fde047", "#4ade80", "#fff3cc", "#fb923c"],
      sendGlow: "rgba(251, 191, 36, 0.44)",
      heat: [
        "rgba(255, 255, 255, 0.055)",
        "rgba(244, 63, 94, 0.28)",
        "rgba(251, 113, 133, 0.54)",
        "rgba(245, 158, 11, 0.78)",
        "#fde047",
      ],
      bars: [
        "linear-gradient(90deg, #e11d48, #fb7185)",
        "linear-gradient(90deg, #d97706, #fbbf24)",
        "linear-gradient(90deg, #10b981, #4ade80)",
        "linear-gradient(90deg, #ea580c, #fdba74)",
      ],
    },
    frost: {
      auroraTop:
        "radial-gradient(64% 110% at 50% -16%, rgba(186, 230, 253, 0.11), transparent 68%)",
      cardBg: "",
      homeBg: "linear-gradient(150deg, rgba(16, 21, 30, 0.84), rgba(12, 16, 24, 0.89))",
      cardBorder: "rgba(186, 230, 253, 0.22)",
      cardFocusBorder: "rgba(186, 230, 253, 0.46)",
      cardGlow:
        "0 14px 34px rgba(0, 0, 0, 0.36), inset 0 1px 0 rgba(224, 242, 254, 0.16)",
      cardFocusGlow:
        "0 18px 42px rgba(0, 0, 0, 0.44), 0 0 22px rgba(125, 211, 252, 0.14), inset 0 1px 0 rgba(240, 249, 255, 0.24)",
      sheenColor: "rgba(186, 230, 253, 0.14)",
      accentPrimary: "#7dd3fc",
      accentGold: "#fef08a",
      accentIce: "#e0f2fe",
      snowTop: "#f8fcff",
      snowMid: "#dff1ff",
      snowShadow: "rgba(125, 211, 252, 0.26)",
      frostStroke: "rgba(219, 244, 255, 0.56)",
      bulbs: ["#fff8e1", "#bae6fd", "#f8fafc", "#67e8f9", "#fff8e1", "#fb7185"],
      sendGlow: "rgba(125, 211, 252, 0.38)",
      heat: [
        "rgba(255, 255, 255, 0.055)",
        "rgba(125, 211, 252, 0.26)",
        "rgba(56, 189, 248, 0.52)",
        "rgba(186, 230, 253, 0.8)",
        "#fef08a",
      ],
      bars: [
        "linear-gradient(90deg, #0284c7, #7dd3fc)",
        "linear-gradient(90deg, #06b6d4, #a5f3fc)",
        "linear-gradient(90deg, #6366f1, #a5b4fc)",
        "linear-gradient(90deg, #eab308, #fef08a)",
      ],
    },
  };

  const SNOW_COUNTS = { off: 0, light: 34, normal: 72, heavy: 128 };

  function normalizeOptions(raw) {
    const opts = raw && typeof raw === "object" ? raw : {};
    const preset = Object.prototype.hasOwnProperty.call(PRESETS, opts.preset)
      ? opts.preset
      : "aurora";
    const snowIntensity = Object.prototype.hasOwnProperty.call(SNOW_COUNTS, opts.snowIntensity)
      ? opts.snowIntensity
      : "normal";
    return {
      enabled: Boolean(opts.enabled),
      preset,
      snowIntensity,
      opticalPrism: opts.opticalPrism !== false,
      fairyLights: opts.fairyLights !== false,
      contextVial: opts.contextVial !== false,
      homeDashboard: opts.homeDashboard !== false,
      chinese:
        Boolean(opts.chinese) ||
        (typeof navigator !== "undefined" &&
          String(navigator.language || "").toLowerCase().startsWith("zh")),
    };
  }

  function markSafe(el) {
    el.setAttribute("data-agyt-xmas", "1");
    el.setAttribute("data-agyt-no-tr", "1");
    return el;
  }

  function formatTokens(n) {
    const v = Number(n) || 0;
    if (v >= 1e9) return (v / 1e9).toFixed(2) + "B";
    if (v >= 1e6) return (v / 1e6).toFixed(2) + "M";
    if (v >= 1e3) return (v >= 1e5 ? Math.round(v / 1e3) : (v / 1e3).toFixed(1)) + "K";
    return String(Math.round(v));
  }

  function escapeHtml(s) {
    return String(s || "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function buildSnowdriftSvg() {
    return `<svg viewBox="0 0 600 18" preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <linearGradient id="agytXmasSnowGrad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--agyt-xmas-snow-top)"/>
          <stop offset="68%" stop-color="var(--agyt-xmas-snow-mid)"/>
          <stop offset="100%" stop-color="var(--agyt-xmas-snow-shadow)"/>
        </linearGradient>
      </defs>
      <path d="M0,18 L0,12 Q24,4 56,9 T118,8 T184,7 T254,9 T322,6 T392,9 T462,7 T532,9 T600,11 L600,18 Z" fill="url(#agytXmasSnowGrad)" opacity="0.96"/>
      <path d="M12,13 Q42,6 76,10 T152,9 T228,11 T310,7 T388,10 T470,8 T546,10 T592,13" fill="none" stroke="rgba(255,255,255,0.72)" stroke-width="1.2" stroke-linecap="round"/>
      <circle cx="94" cy="9" r="1.2" fill="#fff" opacity="0.9"/>
      <circle cx="268" cy="8.5" r="1" fill="#fff" opacity="0.85"/>
      <circle cx="448" cy="8" r="1.3" fill="#fff" opacity="0.9"/>
    </svg>`;
  }

  function buildFrostCornerSvg(mirror) {
    const transform = mirror ? ' transform="translate(120 0) scale(-1 1)"' : "";
    return `<svg viewBox="0 0 120 74" preserveAspectRatio="none" aria-hidden="true">
      <g${transform} stroke="var(--agyt-xmas-frost-stroke)" fill="none" stroke-linecap="round">
        <path d="M0,74 L38,52 M12,74 L48,46 M26,74 L74,56 M0,56 L30,44 M0,40 L18,34" stroke-width="0.9" opacity="0.72"/>
        <path d="M22,61 L20,51 M22,61 L32,62 M34,53 L32,43 M46,64 L54,56 M46,64 L56,69 M14,48 L22,42" stroke-width="0.7" opacity="0.62"/>
        <path d="M4,68 L62,68 M6,62 L40,62 M0,70 L90,72" stroke-width="0.6" opacity="0.46"/>
        <circle cx="18" cy="64" r="1.1" fill="rgba(255,255,255,0.72)" stroke="none"/>
        <circle cx="38" cy="54" r="0.9" fill="rgba(255,255,255,0.62)" stroke="none"/>
        <circle cx="58" cy="66" r="1" fill="rgba(255,255,255,0.55)" stroke="none"/>
        <circle cx="11" cy="46" r="0.85" fill="rgba(255,255,255,0.5)" stroke="none"/>
      </g>
    </svg>`;
  }

  function buildVialSvgMarkup(clipId) {
    return `<svg class="agyt-xmas-vial-svg" viewBox="0 0 22 26" aria-hidden="true">
      <defs>
        <clipPath id="${clipId}">
          <path d="M8.5,6.2 L13.5,6.2 L13.5,9.5 C16.6,11.2 18.2,14.2 18.2,17.4 C18.2,21.5 15.1,24 11,24 C6.9,24 3.8,21.5 3.8,17.4 C3.8,14.2 5.4,11.2 8.5,9.5 Z"/>
        </clipPath>
      </defs>
      <rect x="8.2" y="1.4" width="5.6" height="3.2" rx="1.2" fill="#d97706" stroke="rgba(254,243,199,0.55)" stroke-width="0.6"/>
      <path d="M7.6,4.8 Q11,3.6 14.4,4.8" fill="none" stroke="#f8fafc" stroke-width="1.3" stroke-linecap="round"/>
      <path d="M8.5,6.2 L13.5,6.2 L13.5,9.5 C16.6,11.2 18.2,14.2 18.2,17.4 C18.2,21.5 15.1,24 11,24 C6.9,24 3.8,21.5 3.8,17.4 C3.8,14.2 5.4,11.2 8.5,9.5 Z" fill="rgba(12, 20, 30, 0.62)"/>
      <g clip-path="url(#${clipId})">
        <path class="agyt-xmas-vial-wave-back" d="M2,21 L20,21 L20,26 L2,26 Z" fill="var(--vial-color-dim, rgba(52,211,153,0.45))"/>
        <path class="agyt-xmas-vial-wave-front" d="M2,21 L20,21 L20,26 L2,26 Z" fill="var(--vial-color, #34d399)"/>
        <circle class="agyt-xmas-vial-dot" cx="8" cy="19" r="0.85" fill="#ffffff" opacity="0.82"/>
        <circle class="agyt-xmas-vial-dot" cx="13.5" cy="16.5" r="0.7" fill="#fef08a" opacity="0.76"/>
        <circle class="agyt-xmas-vial-dot" cx="11" cy="21" r="0.65" fill="#e0f2fe" opacity="0.8"/>
      </g>
      <path d="M8.5,6.2 L13.5,6.2 L13.5,9.5 C16.6,11.2 18.2,14.2 18.2,17.4 C18.2,21.5 15.1,24 11,24 C6.9,24 3.8,21.5 3.8,17.4 C3.8,14.2 5.4,11.2 8.5,9.5 Z" fill="none" stroke="rgba(224,242,254,0.68)" stroke-width="1"/>
      <path d="M6.4,13.6 C5.7,15.2 5.6,17.6 6.5,19.8" fill="none" stroke="rgba(255,255,255,0.58)" stroke-width="1.1" stroke-linecap="round"/>
    </svg>`;
  }

  function buildSpeedStarSvgMarkup(uid) {
    return `<svg class="agyt-xmas-metric-svg agyt-xmas-speed-svg" viewBox="0 0 22 24" aria-hidden="true">
      <defs>
        <linearGradient id="agytXmasStar-${uid}" x1="7" y1="3" x2="18" y2="16" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#ffffff"/>
          <stop offset="40%" stop-color="#fef08a"/>
          <stop offset="100%" stop-color="#f59e0b"/>
        </linearGradient>
        <linearGradient id="agytXmasTrailA-${uid}" x1="2.5" y1="20.5" x2="12.5" y2="11" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="rgba(125,211,252,0)"/>
          <stop offset="55%" stop-color="rgba(186,230,253,0.72)"/>
          <stop offset="100%" stop-color="#fef08a"/>
        </linearGradient>
        <linearGradient id="agytXmasTrailB-${uid}" x1="4.5" y1="22" x2="14" y2="13.5" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="rgba(251,191,36,0)"/>
          <stop offset="100%" stop-color="rgba(253,224,71,0.88)"/>
        </linearGradient>
      </defs>
      <path d="M2.6,19.8 Q6.8,15.4 12.2,11.8" fill="none" stroke="url(#agytXmasTrailA-${uid})" stroke-width="2.1" stroke-linecap="round"/>
      <path d="M5.4,21.5 Q9.2,18 13.8,14.2" fill="none" stroke="url(#agytXmasTrailB-${uid})" stroke-width="1.35" stroke-linecap="round"/>
      <path d="M14.2,2.6 L15.6,7.6 L20.4,9 L15.6,10.5 L14.2,15.4 L12.7,10.5 L7.8,9 L12.7,7.6 Z" fill="url(#agytXmasStar-${uid})" stroke="rgba(255,255,255,0.76)" stroke-width="0.7" stroke-linejoin="round"/>
      <circle cx="14.2" cy="9" r="1.45" fill="#ffffff" opacity="0.92"/>
      <circle cx="6.2" cy="12.6" r="0.95" fill="#e0f2fe" opacity="0.88"/>
      <circle cx="9.4" cy="18.8" r="0.85" fill="#fde047" opacity="0.84"/>
    </svg>`;
  }

  function buildCacheTreeSvgMarkup(uid) {
    return `<svg class="agyt-xmas-metric-svg agyt-xmas-cache-svg" viewBox="0 0 22 26" aria-hidden="true">
      <defs>
        <linearGradient id="agytXmasTree-${uid}" x1="11" y1="5" x2="11" y2="21.5" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="var(--cache-tree-top, #6ee7b7)"/>
          <stop offset="55%" stop-color="var(--cache-tree-mid, #10b981)"/>
          <stop offset="100%" stop-color="var(--cache-tree-deep, #047857)"/>
        </linearGradient>
      </defs>
      <rect x="9.1" y="20.2" width="3.8" height="3.8" rx="1" fill="#b45309" stroke="rgba(254,243,199,0.52)" stroke-width="0.6"/>
      <path d="M11,11.6 L18.5,20.8 L3.5,20.8 Z" fill="url(#agytXmasTree-${uid})" stroke="rgba(224,252,242,0.45)" stroke-width="0.7" stroke-linejoin="round"/>
      <path d="M11,8.2 L17.1,16.4 L4.9,16.4 Z" fill="url(#agytXmasTree-${uid})" stroke="rgba(224,252,242,0.55)" stroke-width="0.7" stroke-linejoin="round"/>
      <path d="M11,5.2 L15.4,11.8 L6.6,11.8 Z" fill="url(#agytXmasTree-${uid})" stroke="rgba(236,253,245,0.72)" stroke-width="0.75" stroke-linejoin="round"/>
      <path d="M7.3,11.5 Q11,12.7 14.7,11.5 M5.8,16.1 Q11,17.5 16.2,16.1 M4.7,20.5 Q11,21.8 17.3,20.5" fill="none" stroke="rgba(248,252,255,0.82)" stroke-width="1.05" stroke-linecap="round"/>
      <path d="M11,1.3 L11.75,3.25 L13.8,3.9 L11.75,4.55 L11,6.5 L10.25,4.55 L8.2,3.9 L10.25,3.25 Z" fill="#fef08a" stroke="rgba(245,158,11,0.72)" stroke-width="0.45" stroke-linejoin="round"/>
      <circle cx="9.2" cy="14.2" r="1.05" fill="#fb7185"/>
      <circle cx="13.2" cy="14.7" r="0.95" fill="#fde047"/>
      <circle cx="11.2" cy="18.3" r="1.05" fill="#e0f2fe"/>
      <circle cx="14.5" cy="18.8" r="0.9" fill="#fde047"/>
    </svg>`;
  }

  function buildStylesheet(opts) {
    const p = PRESETS[opts.preset] || PRESETS.aurora;
    const springSnappy =
      "linear(0, 0.009, 0.035 2.1%, 0.141, 0.281 6.7%, 0.723 12.9%, 0.938 16.7%, 1.017, 1.077, 1.121, 1.149 24.3%, 1.159, 1.163, 1.161, 1.154 29.9%, 1.129 32.8%, 1.051 39.6%, 1.017 43.1%, 0.991, 0.977 51%, 0.974 53.8%, 0.975 57.1%, 0.997 69.8%, 1.003 76.9%, 1.004 83.8%, 1)";
    const springGentle =
      "linear(0, 0.006, 0.025 2.8%, 0.101 6.1%, 0.539 18.9%, 0.721 25.3%, 0.849 31.5%, 0.937 38.1%, 0.968 41.8%, 0.991 45.7%, 1.006 50.1%, 1.015 55%, 1.017 63.9%, 1.001 85.6%, 1)";

    const opticalCss = opts.opticalPrism
      ? `
      ${COMPOSER_SELECTOR} {
        ${p.cardBg ? `background: ${p.cardBg} !important;` : ""}
        border-color: ${p.cardBorder} !important;
        box-shadow: ${p.cardGlow} !important;
        backdrop-filter: blur(18px) saturate(148%) !important;
        -webkit-backdrop-filter: blur(18px) saturate(148%) !important;
        transition:
          transform 420ms var(--agyt-spring-gentle),
          box-shadow 360ms ease,
          border-color 280ms ease !important;
      }
      ${COMPOSER_SELECTOR}:focus-within {
        border-color: ${p.cardFocusBorder} !important;
        box-shadow: ${p.cardFocusGlow} !important;
        transform: translateY(-1px);
      }
      button[data-testid="input-send-button"]:not(:disabled) {
        box-shadow: 0 0 18px ${p.sendGlow}, inset 0 1px 0 rgba(255,255,255,0.32) !important;
        transition: transform 340ms var(--agyt-spring-snappy), box-shadow 260ms ease !important;
      }
      button[data-testid="input-send-button"]:not(:disabled):hover {
        transform: scale(1.06);
      }
      button[data-testid="input-send-button"]:not(:disabled):active {
        transform: scale(0.93);
      }
      .agyt-pill,
      .agyt-phrase-trigger,
      .agyt-thought-toggle {
        backdrop-filter: blur(12px) saturate(142%);
        -webkit-backdrop-filter: blur(12px) saturate(142%);
        border-color: ${p.cardBorder} !important;
        transition:
          transform 320ms var(--agyt-spring-snappy),
          background 180ms ease,
          border-color 200ms ease,
          box-shadow 220ms ease !important;
      }
      .agyt-pill:hover,
      .agyt-phrase-trigger:hover,
      .agyt-thought-toggle:hover {
        transform: translateY(-1px);
        box-shadow: 0 4px 14px rgba(0, 0, 0, 0.25), inset 0 1px 0 rgba(255, 255, 255, 0.16);
      }
      .agyt-pill:active,
      .agyt-phrase-trigger:active,
      .agyt-thought-toggle:active {
        transform: scale(0.95);
      }
      #agy-toolkit-footer-dock {
        overflow: visible !important;
        gap: 5px !important;
        border-left-color: ${p.cardBorder} !important;
      }
      #agy-toolkit-footer-dock .agyt-metrics {
        background: linear-gradient(135deg, rgba(16, 26, 34, 0.72), rgba(11, 17, 24, 0.82)) !important;
        border: 1px solid ${p.cardBorder} !important;
        box-shadow: 0 4px 14px rgba(0, 0, 0, 0.28), inset 0 1px 0 rgba(235, 248, 255, 0.18) !important;
        color: rgba(236, 244, 252, 0.94) !important;
        padding: 0 9px !important;
        height: 23px !important;
      }
      #agy-toolkit-footer-dock .agyt-metrics:hover {
        border-color: ${p.cardFocusBorder} !important;
        box-shadow: 0 6px 18px rgba(0, 0, 0, 0.34), 0 0 14px ${p.sendGlow}, inset 0 1px 0 rgba(255, 255, 255, 0.24) !important;
      }
      #agy-toolkit-footer-dock .agyt-wd {
        background: rgba(14, 22, 30, 0.68) !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.12) !important;
        height: 23px !important;
      }
      #agy-toolkit-footer-dock .agyt-sep {
        background: ${p.accentGold} !important;
        opacity: 0.48;
      }
      #agy-toolkit-popover {
        overflow: hidden !important;
        background: ${p.homeBg} !important;
        border: 1px solid ${p.cardBorder} !important;
        box-shadow: ${p.cardGlow} !important;
        border-radius: 14px !important;
      }
      #agy-toolkit-popover::before {
        content: "";
        position: absolute;
        inset: 0 0 auto 0;
        height: 2px;
        background: linear-gradient(90deg, transparent, ${p.accentPrimary}, ${p.accentGold}, ${p.accentIce}, transparent);
        opacity: 0.78;
      }
      #agy-toolkit-popover .agyt-pop-box {
        background: rgba(255, 255, 255, 0.04) !important;
        border: 1px solid rgba(255, 255, 255, 0.08) !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.08) !important;
      }
      #agy-toolkit-popover .agyt-pop-track {
        height: 6px !important;
        background: rgba(255, 255, 255, 0.08) !important;
        border: 1px solid rgba(255, 255, 255, 0.06) !important;
      }
      #agy-toolkit-popover .agyt-pop-fill {
        background: linear-gradient(90deg, ${p.accentPrimary}, ${p.accentIce}, ${p.accentGold}) !important;
        box-shadow: 0 0 10px ${p.sendGlow} !important;
      }
      #agy-toolkit-popover .agyt-pop-switch.is-on {
        border-color: ${p.cardFocusBorder} !important;
        box-shadow: 0 0 10px ${p.sendGlow} !important;
      }
      #agy-toolkit-popover .agyt-pop-switch.is-on .agyt-pop-switch-track {
        background: ${p.accentPrimary} !important;
      }
      .agyt-phrase-panel {
        background: ${p.homeBg} !important;
        border-color: ${p.cardBorder} !important;
        box-shadow: ${p.cardGlow} !important;
      }
      [data-testid="thinking-collapsible-trigger"],
      [data-testid="worked-for-collapsible"] {
        transition: transform 300ms var(--agyt-spring-gentle), background 200ms ease, border-color 200ms ease;
      }
      a[href*="/c/"] {
        transition: transform 300ms var(--agyt-spring-gentle), background 180ms ease, border-color 180ms ease;
      }
      a[href*="/c/"]:hover {
        transform: translateX(2px);
      }
      `
      : "";

    return `
      :root {
        --agyt-spring-snappy: ${springSnappy};
        --agyt-spring-gentle: ${springGentle};
        --agyt-xmas-accent: ${p.accentPrimary};
        --agyt-xmas-gold: ${p.accentGold};
        --agyt-xmas-ice: ${p.accentIce};
        --agyt-xmas-snow-top: ${p.snowTop};
        --agyt-xmas-snow-mid: ${p.snowMid};
        --agyt-xmas-snow-shadow: ${p.snowShadow};
        --agyt-xmas-frost-stroke: ${p.frostStroke};
        --agyt-xmas-sheen: ${p.sheenColor};
        --agyt-xmas-border: ${p.cardBorder};
        --agyt-xmas-home-bg: ${p.homeBg};
        --agyt-xmas-heat-0: ${p.heat[0]};
        --agyt-xmas-heat-1: ${p.heat[1]};
        --agyt-xmas-heat-2: ${p.heat[2]};
        --agyt-xmas-heat-3: ${p.heat[3]};
        --agyt-xmas-heat-4: ${p.heat[4]};
      }
      #${AURORA_ID} {
        position: fixed;
        inset: 0 0 auto 0;
        height: 240px;
        pointer-events: none;
        z-index: 4;
        background: ${p.auroraTop};
        opacity: ${opts.opticalPrism ? 0.92 : 0.45};
        animation: agytXmasAuroraBreathe 11s ease-in-out infinite alternate;
      }
      @keyframes agytXmasAuroraBreathe {
        0% { opacity: 0.68; transform: scaleX(1) translateY(0); }
        100% { opacity: 1; transform: scaleX(1.03) translateY(4px); }
      }
      #${CANVAS_ID} {
        position: fixed;
        inset: 0;
        width: 100vw;
        height: 100vh;
        pointer-events: none;
        z-index: 12;
      }
      /* 加号（暖金）与麦克风（冰蓝）在冰霜纹理上提亮 + 深色半透圆底 */
      [data-agyt-xmas-plus="1"] {
        color: #FFE1A6 !important;
        background: rgba(10, 16, 24, 0.58) !important;
        border: 1px solid rgba(255, 225, 166, 0.28) !important;
        border-radius: 999px !important;
        box-shadow: 0 2px 10px rgba(0, 0, 0, 0.36), inset 0 1px 0 rgba(255, 236, 196, 0.22) !important;
        transition: transform 320ms var(--agyt-spring-snappy), background 180ms ease, border-color 200ms ease !important;
      }
      [data-agyt-xmas-plus="1"]:hover {
        background: rgba(20, 26, 36, 0.78) !important;
        border-color: rgba(255, 225, 166, 0.54) !important;
        transform: scale(1.07);
      }
      [data-agyt-xmas-plus="1"] svg {
        stroke-width: 2.1 !important;
        filter: drop-shadow(0 0 4px rgba(255, 225, 166, 0.42));
      }
      [data-agyt-xmas-mic="1"] {
        color: #D7F3FF !important;
        background: rgba(10, 16, 24, 0.58) !important;
        border: 1px solid rgba(215, 243, 255, 0.28) !important;
        border-radius: 999px !important;
        box-shadow: 0 2px 10px rgba(0, 0, 0, 0.36), inset 0 1px 0 rgba(224, 246, 255, 0.24) !important;
        transition: transform 320ms var(--agyt-spring-snappy), background 180ms ease, border-color 200ms ease !important;
      }
      [data-agyt-xmas-mic="1"]:hover {
        background: rgba(20, 28, 38, 0.78) !important;
        border-color: rgba(215, 243, 255, 0.54) !important;
        transform: scale(1.07);
      }
      [data-agyt-xmas-mic="1"] svg {
        stroke-width: 2 !important;
        filter: drop-shadow(0 0 4px rgba(215, 243, 255, 0.46));
      }
      #${STAGE_ID} {
        position: fixed;
        pointer-events: none;
        z-index: 15;
        left: 0;
        top: 0;
        width: 0;
        height: 0;
        display: none;
      }
      #${STAGE_ID}.is-visible {
        display: block;
      }
      .agyt-xmas-prism-sheen {
        position: absolute;
        inset: 0;
        border-radius: inherit;
        pointer-events: none;
        opacity: 0;
        transition: opacity 260ms ease;
        background: radial-gradient(
          260px circle at var(--agyt-mx, 50%) var(--agyt-my, 0%),
          var(--agyt-xmas-sheen),
          transparent 70%
        );
      }
      #${STAGE_ID}.is-hover .agyt-xmas-prism-sheen {
        opacity: 1;
      }
      .agyt-xmas-snowcap {
        position: absolute;
        top: -11px;
        left: 12px;
        right: 12px;
        height: 16px;
        pointer-events: none;
        filter: drop-shadow(0 2px 6px rgba(186, 230, 253, 0.25));
      }
      .agyt-xmas-snowcap svg {
        width: 100%;
        height: 100%;
        display: block;
      }
      .agyt-xmas-frost-frame {
        position: absolute;
        inset: 0;
        border-radius: inherit;
        overflow: hidden;
        pointer-events: none;
      }
      .agyt-xmas-frost-corner {
        position: absolute;
        bottom: 0;
        width: 118px;
        height: 70px;
        opacity: 0.85;
        pointer-events: none;
      }
      .agyt-xmas-frost-corner.is-left {
        left: 0;
        background: radial-gradient(ellipse at 0% 100%, rgba(219, 244, 255, 0.16), transparent 68%);
      }
      .agyt-xmas-frost-corner.is-right {
        right: 0;
        background: radial-gradient(ellipse at 100% 100%, rgba(219, 244, 255, 0.18), transparent 68%);
      }
      .agyt-xmas-frost-corner svg {
        width: 100%;
        height: 100%;
        display: block;
      }

      /* 512K 圣诞上下文雪景水瓶与速度/缓存微雕图标（默认内嵌融合进指标胶囊，关闭主题无损还原） */
      [data-agyt-xmas-vial-inline="1"] > svg:not(.agyt-xmas-vial-svg),
      [data-agyt-xmas-metric-inline] > svg:not(.agyt-xmas-metric-svg) {
        display: none !important;
      }
      .agyt-xmas-inline-metric {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 15px;
        height: 18px;
        margin-right: 1px;
        flex-shrink: 0;
        transition: transform 320ms var(--agyt-spring-snappy);
      }
      .agyt-xmas-inline-metric:hover {
        transform: scale(1.16) rotate(4deg);
      }
      .agyt-xmas-inline-metric .agyt-xmas-metric-svg {
        width: 15px;
        height: 18px;
        display: block;
      }
      .agyt-xmas-inline-metric .agyt-xmas-speed-svg {
        filter: drop-shadow(0 0 5px rgba(251, 191, 36, 0.48));
      }
      .agyt-xmas-inline-metric.is-thinking .agyt-xmas-speed-svg {
        animation: agytXmasStarPulse 1.6s ease-in-out infinite alternate;
      }
      .agyt-xmas-inline-metric .agyt-xmas-cache-svg {
        filter: drop-shadow(0 0 5px var(--cache-glow, rgba(52, 211, 153, 0.44)));
      }
      @keyframes agytXmasStarPulse {
        0% { transform: scale(0.96); filter: drop-shadow(0 0 4px rgba(251, 191, 36, 0.4)); }
        100% { transform: scale(1.09); filter: drop-shadow(0 0 8px rgba(253, 224, 71, 0.72)); }
      }
      @keyframes agytXmasPopStar {
        0% { transform: scale(1) rotate(0deg); }
        38% { transform: scale(1.34) rotate(14deg); filter: drop-shadow(0 0 11px rgba(253, 224, 71, 0.92)); }
        100% { transform: scale(1) rotate(0deg); }
      }
      @keyframes agytXmasTreeSway {
        0% { transform: rotate(0deg) scale(1); }
        22% { transform: rotate(-13deg) scale(1.18); filter: drop-shadow(0 0 10px rgba(52, 211, 153, 0.85)); }
        52% { transform: rotate(11deg) scale(1.16); filter: drop-shadow(0 0 10px rgba(251, 191, 36, 0.85)); }
        78% { transform: rotate(-5deg) scale(1.06); }
        100% { transform: rotate(0deg) scale(1); }
      }
      @keyframes agytXmasVialShake {
        0% { transform: rotate(0deg) scale(1); }
        20% { transform: rotate(-16deg) scale(1.16); }
        45% { transform: rotate(14deg) scale(1.16); }
        70% { transform: rotate(-8deg) scale(1.08); }
        100% { transform: rotate(0deg) scale(1); }
      }
      .agyt-xmas-inline-metric.is-pop .agyt-xmas-speed-svg {
        animation: agytXmasPopStar 520ms var(--agyt-spring-snappy);
      }
      .agyt-xmas-inline-metric.is-celebrate .agyt-xmas-cache-svg {
        animation: agytXmasTreeSway 640ms var(--agyt-spring-gentle);
      }
      .agyt-xmas-inline-vial.is-shake .agyt-xmas-vial-svg {
        animation: agytXmasVialShake 560ms var(--agyt-spring-gentle);
      }
      .agyt-xmas-inline-vial {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 15px;
        height: 18px;
        margin-right: 1px;
        cursor: pointer;
        flex-shrink: 0;
        transition: transform 320ms var(--agyt-spring-snappy);
      }
      .agyt-xmas-inline-vial:hover {
        transform: scale(1.16) rotate(-4deg);
      }
      .agyt-xmas-inline-vial .agyt-xmas-vial-svg {
        width: 15px;
        height: 18px;
      }
      [${VIAL_ATTR}] {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        height: 24px;
        padding: 0 8px 0 5px;
        margin-inline: 6px;
        border-radius: 999px;
        border: 1px solid var(--agyt-xmas-border);
        background: rgba(12, 18, 28, 0.56);
        backdrop-filter: blur(12px) saturate(140%);
        -webkit-backdrop-filter: blur(12px) saturate(140%);
        color: rgba(232, 240, 250, 0.9);
        font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
        font-size: 11px;
        font-variant-numeric: tabular-nums;
        line-height: 1;
        cursor: pointer;
        flex: 0 0 auto;
        white-space: nowrap;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.12), 0 4px 12px rgba(0, 0, 0, 0.24);
        transition:
          transform 340ms var(--agyt-spring-snappy),
          border-color 220ms ease,
          box-shadow 220ms ease;
      }
      [${VIAL_ATTR}]:hover {
        transform: translateY(-1px) scale(1.03);
        border-color: var(--agyt-xmas-gold);
        box-shadow: 0 0 16px rgba(52, 211, 153, 0.22), inset 0 1px 0 rgba(255, 255, 255, 0.22);
      }
      [${VIAL_ATTR}]:active {
        transform: scale(0.94);
      }
      .agyt-xmas-vial-svg {
        width: 17px;
        height: 20px;
        display: block;
        flex-shrink: 0;
        filter: drop-shadow(0 0 5px var(--vial-glow, rgba(52, 211, 153, 0.35)));
      }
      .agyt-xmas-vial-pct {
        font-weight: 600;
        color: var(--vial-color, var(--agyt-xmas-accent));
      }
      .agyt-xmas-vial-cap {
        color: rgba(186, 204, 224, 0.72);
        font-size: 10.5px;
      }
      @media (max-width: 780px) {
        .agyt-xmas-vial-cap {
          display: none;
        }
      }
      #${VIAL_TIP_ID} {
        position: fixed;
        z-index: 99998;
        min-width: 214px;
        padding: 10px 12px;
        border-radius: 12px;
        background: var(--agyt-xmas-home-bg);
        backdrop-filter: blur(18px) saturate(150%);
        -webkit-backdrop-filter: blur(18px) saturate(150%);
        border: 1px solid var(--agyt-xmas-border);
        box-shadow: 0 14px 36px rgba(0, 0, 0, 0.5), inset 0 1px 0 rgba(255, 255, 255, 0.14);
        color: rgba(235, 242, 252, 0.94);
        font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
        font-size: 11.5px;
        font-variant-numeric: tabular-nums;
        pointer-events: none;
        opacity: 0;
        transform: translateY(6px) scale(0.96);
        transition: opacity 180ms ease, transform 320ms var(--agyt-spring-snappy);
      }
      #${VIAL_TIP_ID}.is-open {
        opacity: 1;
        transform: translateY(0) scale(1);
      }
      .agyt-xmas-vtip-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-weight: 600;
        margin-bottom: 7px;
        padding-bottom: 6px;
        border-bottom: 1px solid rgba(255, 255, 255, 0.08);
      }
      .agyt-xmas-vtip-row {
        display: flex;
        justify-content: space-between;
        gap: 12px;
        margin-top: 4px;
        color: rgba(186, 200, 220, 0.82);
      }
      .agyt-xmas-vtip-row strong {
        color: #f8fafc;
        font-weight: 600;
      }

      /* 空白首页圣诞光学用量看板 */
      #${HOME_ID} {
        position: fixed;
        z-index: 14;
        left: 50%;
        top: 50%;
        transform: translate(-50%, -50%) scale(0.97);
        width: min(760px, calc(100vw - 88px));
        opacity: 0;
        pointer-events: none;
        display: none;
        font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
        font-variant-numeric: tabular-nums;
        color: rgba(236, 243, 252, 0.94);
        transition:
          opacity 280ms ease,
          transform 420ms var(--agyt-spring-gentle);
      }
      #${HOME_ID}.is-visible {
        display: block;
        opacity: 1;
        pointer-events: auto;
        transform: translate(-50%, -50%) scale(1);
      }
      #${HOME_ID}.is-collapsed .agyt-xmas-home-body,
      #${HOME_ID}.is-collapsed .agyt-xmas-home-foot {
        display: none;
      }
      .agyt-xmas-home-card {
        position: relative;
        overflow: hidden;
        border-radius: 18px;
        padding: 18px 20px 14px;
        background: var(--agyt-xmas-home-bg);
        backdrop-filter: blur(22px) saturate(155%);
        -webkit-backdrop-filter: blur(22px) saturate(155%);
        border: 1px solid var(--agyt-xmas-border);
        box-shadow:
          0 22px 54px rgba(0, 0, 0, 0.56),
          0 0 36px rgba(52, 211, 153, 0.08),
          inset 0 1px 0 rgba(255, 255, 255, 0.16);
      }
      .agyt-xmas-home-card::before {
        content: "";
        position: absolute;
        inset: 0 0 auto 0;
        height: 2px;
        background: linear-gradient(90deg, transparent, var(--agyt-xmas-accent), var(--agyt-xmas-gold), var(--agyt-xmas-ice), transparent);
        opacity: 0.72;
      }
      .agyt-xmas-home-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
        margin-bottom: 14px;
      }
      .agyt-xmas-home-title-wrap {
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .agyt-xmas-home-greeting {
        font-size: 18px;
        font-weight: 700;
        letter-spacing: -0.01em;
        background: linear-gradient(90deg, #f8fafc, var(--agyt-xmas-ice), var(--agyt-xmas-gold));
        -webkit-background-clip: text;
        background-clip: text;
        color: transparent;
      }
      .agyt-xmas-home-badge {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        font-size: 10.5px;
        letter-spacing: 0.08em;
        text-transform: uppercase;
        color: rgba(186, 208, 226, 0.72);
      }
      .agyt-xmas-home-badge-dot {
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: var(--agyt-xmas-accent);
        box-shadow: 0 0 8px var(--agyt-xmas-accent);
      }
      .agyt-xmas-home-controls {
        display: inline-flex;
        align-items: center;
        gap: 4px;
      }
      .agyt-xmas-range-btn {
        border: 1px solid transparent;
        background: rgba(255, 255, 255, 0.04);
        color: rgba(190, 204, 224, 0.76);
        border-radius: 999px;
        padding: 3px 10px;
        font-size: 11px;
        cursor: pointer;
        transition: all 180ms ease;
      }
      .agyt-xmas-range-btn:hover {
        color: #fff;
        background: rgba(255, 255, 255, 0.1);
      }
      .agyt-xmas-range-btn.is-active {
        color: #f8fafc;
        background: rgba(255, 255, 255, 0.12);
        border-color: var(--agyt-xmas-border);
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.18);
      }
      .agyt-xmas-home-body {
        display: grid;
        grid-template-columns: minmax(0, 1.32fr) minmax(0, 1fr);
        gap: 18px;
        align-items: start;
      }
      @media (max-width: 680px) {
        .agyt-xmas-home-body {
          grid-template-columns: 1fr;
        }
      }
      .agyt-xmas-section-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        font-size: 11px;
        color: rgba(176, 194, 216, 0.76);
        margin-bottom: 8px;
      }
      .agyt-xmas-heatmap {
        display: grid;
        grid-template-columns: repeat(14, minmax(0, 1fr));
        grid-template-rows: repeat(7, 11px);
        grid-auto-flow: column;
        gap: 4px;
      }
      .agyt-xmas-heat-cell {
        border-radius: 3px;
        background: var(--agyt-xmas-heat-0);
        border: 1px solid rgba(255, 255, 255, 0.04);
        transition: transform 240ms var(--agyt-spring-snappy), box-shadow 180ms ease;
      }
      .agyt-xmas-heat-cell[data-lvl="1"] { background: var(--agyt-xmas-heat-1); }
      .agyt-xmas-heat-cell[data-lvl="2"] { background: var(--agyt-xmas-heat-2); }
      .agyt-xmas-heat-cell[data-lvl="3"] { background: var(--agyt-xmas-heat-3); }
      .agyt-xmas-heat-cell[data-lvl="4"] {
        background: var(--agyt-xmas-heat-4);
        box-shadow: 0 0 8px rgba(251, 191, 36, 0.45);
      }
      .agyt-xmas-heat-cell:hover {
        transform: scale(1.28);
        box-shadow: 0 0 10px rgba(255, 255, 255, 0.4);
      }
      .agyt-xmas-model-list {
        display: grid;
        gap: 10px;
      }
      .agyt-xmas-model-row {
        display: grid;
        gap: 4px;
      }
      .agyt-xmas-model-meta {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-size: 11.5px;
      }
      .agyt-xmas-model-name {
        color: rgba(232, 240, 250, 0.92);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        max-width: 170px;
      }
      .agyt-xmas-model-val {
        color: rgba(182, 200, 222, 0.78);
        white-space: nowrap;
      }
      .agyt-xmas-bar-track {
        height: 6px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.07);
        overflow: hidden;
      }
      .agyt-xmas-bar-fill {
        height: 100%;
        border-radius: 999px;
        transition: width 540ms var(--agyt-spring-gentle);
      }
      .agyt-xmas-home-today {
        margin-top: 12px;
        padding: 8px 10px;
        border-radius: 10px;
        background: rgba(255, 255, 255, 0.035);
        border: 1px solid rgba(255, 255, 255, 0.07);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-size: 11px;
        color: rgba(196, 212, 232, 0.84);
      }
      .agyt-xmas-home-foot {
        margin-top: 12px;
        padding-top: 10px;
        border-top: 1px solid rgba(255, 255, 255, 0.07);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        flex-wrap: wrap;
        font-size: 11px;
        color: rgba(172, 190, 212, 0.72);
      }
      /* 原生模型选择器与用量额度面板：零侵入圣诞光学毛玻璃重设计（绝不覆写 position / overflow / z-index） */
      [data-agyt-xmas-menu="model"],
      [data-agyt-xmas-menu="usage"] {
        background-color: rgba(12, 19, 26, 0.92) !important;
        background-image:
          linear-gradient(90deg, transparent, var(--agyt-xmas-accent), var(--agyt-xmas-gold), var(--agyt-xmas-ice), transparent),
          var(--agyt-xmas-home-bg) !important;
        background-size: 100% 2px, 100% 100% !important;
        background-position: top left, top left !important;
        background-repeat: no-repeat !important;
        backdrop-filter: blur(22px) saturate(155%) !important;
        -webkit-backdrop-filter: blur(22px) saturate(155%) !important;
        border: 1px solid var(--agyt-xmas-border) !important;
        border-radius: 16px !important;
        box-shadow:
          0 22px 54px rgba(0, 0, 0, 0.6),
          0 0 28px rgba(52, 211, 153, 0.08),
          inset 0 1px 0 rgba(255, 255, 255, 0.16) !important;
      }
      [data-agyt-xmas-menu="model"] [role="menuitem"],
      [data-agyt-xmas-menu="model"] [role="menuitemradio"],
      [data-agyt-xmas-menu="model"] [role="option"] {
        border-radius: 10px !important;
        margin: 2px 0 !important;
        border: 1px solid transparent !important;
        transition:
          transform 300ms var(--agyt-spring-snappy),
          background 180ms ease,
          border-color 180ms ease !important;
      }
      [data-agyt-xmas-menu="model"] [role="menuitem"]:hover,
      [data-agyt-xmas-menu="model"] [role="menuitem"][data-highlighted],
      [data-agyt-xmas-menu="model"] [role="menuitemradio"]:hover,
      [data-agyt-xmas-menu="model"] [role="menuitemradio"][data-highlighted],
      [data-agyt-xmas-menu="model"] [role="option"]:hover {
        background: rgba(255, 255, 255, 0.075) !important;
        border-color: rgba(255, 255, 255, 0.1) !important;
        transform: translateX(2px);
      }
      [data-agyt-xmas-menu="model"] [aria-checked="true"],
      [data-agyt-xmas-menu="model"] [data-state="checked"] {
        background: linear-gradient(90deg, rgba(52, 211, 153, 0.14), rgba(255, 255, 255, 0.04)) !important;
        border-color: var(--agyt-xmas-border) !important;
      }
      [data-agyt-xmas-upsell="1"] {
        display: none !important;
      }
      [data-agyt-xmas-usage-group="1"] {
        background: rgba(255, 255, 255, 0.035) !important;
        border: 1px solid rgba(255, 255, 255, 0.08) !important;
        border-radius: 12px !important;
        padding: 9px 11px !important;
        margin-top: 8px !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.07) !important;
      }
      .agyt-xmas-quota-bar {
        width: 100%;
        height: 5px;
        margin-top: 6px;
        margin-bottom: 2px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.085);
        border: 1px solid rgba(255, 255, 255, 0.05);
        overflow: hidden;
        pointer-events: none;
      }
      .agyt-xmas-quota-fill {
        height: 100%;
        border-radius: 999px;
        transition: width 480ms var(--agyt-spring-gentle), background 240ms ease;
      }
      @media (prefers-reduced-motion: reduce) {
        #${AURORA_ID} {
          animation: none !important;
        }
      }
      ${opticalCss}
    `;
  }

  function createRuntime() {
    let opts = normalizeOptions({ enabled: false });
    let active = false;
    let rafId = 0;
    let lastTs = 0;
    let observer = null;
    let resizeObserver = null;
    let observedCard = null;

    let styleEl = null;
    let auroraEl = null;
    let canvasEl = null;
    let ctx = null;
    let stageEl = null;
    let snowcapEl = null;
    let frostFrameEl = null;
    let sheenEl = null;
    let homeEl = null;
    let vialTipEl = null;

    let latestMetrics = null;
    let latestHomeSummary = null;
    let homeRange = "30d";
    let homeCollapsed = false;
    const HOST_OFFLINE_MS = 12000;
    let lastHostSyncAt = Date.now();
    let lastStyleSig = "";
    let lastHomeRenderSig = "";
    let lastVialRenderSig = "";

    let flakes = [];
    let bursts = [];
    let meteors = [];
    let pointerX = -9999;
    let pointerY = -9999;
    let windForce = 0;
    let wasThinking = false;
    let isThinking = false;
    let vialSlosh = 0.6;
    let vialPhase = 0;
    let vialHoverAnchor = null;
    let menuScanScheduled = false;
    const polishedTextNodes = new Map();

    const reducedMotion = () =>
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    function createFlake(width, height, randomY) {
      const layerRoll = Math.random();
      // 4 层电影感景深：远密细雪(48%) -> 中景轻飘(34%) -> 近景冰晶(13%) -> 偶尔掠过的近景大雪花(5%)
      const layer =
        layerRoll < 0.48 ? 0 : layerRoll < 0.82 ? 1 : layerRoll < 0.95 ? 2 : 3;
      const radius =
        layer === 0
          ? 0.65 + Math.random() * 0.75
          : layer === 1
            ? 1.35 + Math.random() * 1.15
            : layer === 2
              ? 2.2 + Math.random() * 1.4
              : 5.2 + Math.random() * 3.0;
      return {
        x: Math.random() * Math.max(width, 320),
        y: randomY ? Math.random() * Math.max(height, 240) : -12 - Math.random() * 44,
        r: radius,
        layer,
        vy:
          layer === 0
            ? 12 + Math.random() * 10
            : layer === 1
              ? 24 + Math.random() * 16
              : layer === 2
                ? 38 + Math.random() * 20
                : 54 + Math.random() * 24,
        vx: (Math.random() - 0.5) * (layer === 3 ? 34 : layer === 2 ? 18 : 10),
        phase: Math.random() * Math.PI * 2,
        phaseSpeed: 0.65 + Math.random() * 1.05,
        spin: Math.random() * Math.PI * 2,
        spinSpeed: (Math.random() - 0.5) * (layer === 3 ? 0.9 : 1.4),
        alpha:
          layer === 0
            ? 0.18 + Math.random() * 0.2
            : layer === 1
              ? 0.34 + Math.random() * 0.26
              : layer === 2
                ? 0.5 + Math.random() * 0.28
                : 0.18 + Math.random() * 0.14,
        crystalline: layer === 2 ? Math.random() < 0.62 : layer === 3,
        hero: layer === 3,
      };
    }

    function resizeCanvas() {
      if (!canvasEl) return;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const w = Math.max(window.innerWidth || 0, 1);
      const h = Math.max(window.innerHeight || 0, 1);
      if (canvasEl.width !== Math.round(w * dpr) || canvasEl.height !== Math.round(h * dpr)) {
        canvasEl.width = Math.round(w * dpr);
        canvasEl.height = Math.round(h * dpr);
        if (ctx && typeof ctx.setTransform === "function") {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        }
      }
      reconcileFlakeCount(w, h);
    }

    function reconcileFlakeCount(width, height) {
      const target = reducedMotion()
        ? Math.min(SNOW_COUNTS[opts.snowIntensity] || 0, 22)
        : SNOW_COUNTS[opts.snowIntensity] || 0;
      while (flakes.length < target) {
        flakes.push(createFlake(width, height, true));
      }
      if (flakes.length > target) {
        flakes.length = target;
      }
    }

    function trimBurstPool() {
      if (bursts.length > 140) {
        bursts.splice(0, bursts.length - 140);
      }
      if (meteors.length > 8) {
        meteors.splice(0, meteors.length - 8);
      }
    }

    function triggerIconAnim(el, cls, ms) {
      if (!el || !el.classList) return;
      el.classList.remove(cls);
      try {
        void el.offsetWidth;
      } catch {}
      el.classList.add(cls);
      setTimeout(() => {
        try {
          el.classList.remove(cls);
        } catch {}
      }, ms);
    }

    function spawnBurst(x, y, count) {
      const p = PRESETS[opts.preset] || PRESETS.aurora;
      const colors = [p.accentGold, p.accentPrimary, p.accentIce, "#ffffff"];
      for (let i = 0; i < count; i++) {
        const angle = -Math.PI * 0.1 - Math.random() * Math.PI * 0.8;
        const speed = 55 + Math.random() * 125;
        bursts.push({
          kind: i % 2 === 0 ? "star" : "dot",
          x,
          y,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed - 20,
          gravity: 240,
          sway: 0,
          size: 2 + Math.random() * 2.5,
          life: 0,
          maxLife: 0.75 + Math.random() * 0.55,
          color: colors[i % colors.length],
          star: i % 2 === 0,
        });
      }
      trimBurstPool();
    }

    function spawnSnowGlobeBurst(x, y) {
      const count = reducedMotion() ? 6 : 16;
      const colors = ["#ffffff", "#e0f2fe", "#bae6fd", "#a7f3d0"];
      for (let i = 0; i < count; i++) {
        const angle = -Math.PI * 0.12 - Math.random() * Math.PI * 0.76;
        const speed = 38 + Math.random() * 88;
        const isCrystal = i % 3 !== 0;
        bursts.push({
          kind: isCrystal ? "snow" : "orb",
          x: x + (Math.random() - 0.5) * 14,
          y: y - 2,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed - 18,
          gravity: 95,
          sway: 26 + Math.random() * 24,
          phase: Math.random() * Math.PI * 2,
          size: isCrystal ? 2.1 + Math.random() * 2.1 : 1.5 + Math.random() * 1.4,
          color: colors[i % colors.length],
          life: 0,
          maxLife: 0.75 + Math.random() * 0.55,
          star: isCrystal,
        });
      }
      trimBurstPool();
    }

    function spawnMeteorBurst(x, y) {
      const sparkCount = reducedMotion() ? 6 : 14;
      const colors = ["#ffffff", "#fef08a", "#fde047", "#bae6fd", "#f59e0b"];
      for (let i = 0; i < sparkCount; i++) {
        const angle = -Math.PI * 0.08 - Math.random() * Math.PI * 0.84;
        const speed = 75 + Math.random() * 135;
        bursts.push({
          kind: i % 2 === 0 ? "star" : "orb",
          x,
          y,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed - 26,
          gravity: 170,
          sway: 0,
          size: 1.7 + Math.random() * 2.2,
          color: colors[i % colors.length],
          life: 0,
          maxLife: 0.45 + Math.random() * 0.4,
          star: i % 2 === 0,
        });
      }
      const meteorCount = reducedMotion() ? 1 : 2;
      for (let i = 0; i < meteorCount; i++) {
        const dir = i === 0 ? 1 : -1;
        meteors.push({
          x: x + dir * 4,
          y: y - 4,
          vx: dir * (175 + Math.random() * 95),
          vy: -(115 + Math.random() * 65),
          len: 36 + Math.random() * 22,
          color: i === 0 ? "#fde047" : "#bae6fd",
          life: 0,
          maxLife: 0.62 + Math.random() * 0.24,
        });
      }
      trimBurstPool();
    }

    function spawnTreeCelebration(x, y) {
      const count = reducedMotion() ? 8 : 18;
      const colors = ["#fb7185", "#fde047", "#34d399", "#e0f2fe", "#fbbf24"];
      for (let i = 0; i < count; i++) {
        const angle = -Math.PI * 0.14 - Math.random() * Math.PI * 0.72;
        const speed = 52 + Math.random() * 112;
        const isOrnament = i % 3 !== 2;
        bursts.push({
          kind: isOrnament ? "orb" : "snow",
          x: x + (Math.random() - 0.5) * 10,
          y: y - 4,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed - 24,
          gravity: isOrnament ? 210 : 105,
          sway: isOrnament ? 0 : 22,
          phase: Math.random() * Math.PI * 2,
          size: isOrnament ? 2.0 + Math.random() * 1.7 : 2.2 + Math.random() * 1.6,
          color: colors[i % colors.length],
          life: 0,
          maxLife: 0.6 + Math.random() * 0.5,
          star: !isOrnament,
        });
      }
      trimBurstPool();
    }

    function triggerChipEffect(effectKind, originEl, clientX, clientY) {
      let x = typeof clientX === "number" && Number.isFinite(clientX) ? clientX : 0;
      let y = typeof clientY === "number" && Number.isFinite(clientY) ? clientY : 0;
      if (originEl && originEl.getBoundingClientRect) {
        const r = originEl.getBoundingClientRect();
        if (r && r.width > 0) {
          x = r.left + r.width / 2;
          y = r.top + Math.min(4, r.height * 0.25);
        }
      }

      const dock = document.getElementById("agy-toolkit-footer-dock");
      if (effectKind === "tps") {
        const speedEl =
          dock && dock.querySelector ? dock.querySelector(`[${INLINE_METRIC_ATTR}="tps"]`) : null;
        if (speedEl) triggerIconAnim(speedEl, "is-pop", 520);
        spawnMeteorBurst(x, y);
      } else if (effectKind === "cache") {
        const treeEl =
          dock && dock.querySelector ? dock.querySelector(`[${INLINE_METRIC_ATTR}="cache"]`) : null;
        if (treeEl) triggerIconAnim(treeEl, "is-celebrate", 640);
        spawnTreeCelebration(x, y);
      } else if (effectKind === "vial") {
        vialSlosh = Math.min(5.6, vialSlosh + 3.4);
        const vialEl =
          dock && dock.querySelector ? dock.querySelector(`[${INLINE_VIAL_ATTR}]`) : null;
        if (vialEl) triggerIconAnim(vialEl, "is-shake", 560);
        spawnSnowGlobeBurst(x, y);
      }
    }

    function onMetricsPillClick(e) {
      if (!active) return;
      const target = e && e.target;
      if (!target || typeof target.closest !== "function") return;
      const metricsPill = target.closest("#agy-toolkit-footer-dock .agyt-metrics");
      if (!metricsPill) return;

      const tpsChip = target.closest('[data-agyt-tps-chip="1"], [data-agyt-xmas-metric-inline="tps"]');
      if (tpsChip) {
        triggerChipEffect("tps", tpsChip, e.clientX, e.clientY);
        return;
      }
      const cacheChip = target.closest(
        '[data-agyt-cache-chip="1"], [data-agyt-xmas-metric-inline="cache"]'
      );
      if (cacheChip) {
        triggerChipEffect("cache", cacheChip, e.clientX, e.clientY);
        return;
      }
      const ctxChip = target.closest('[data-agyt-ctx-chip="1"], [data-agyt-xmas-vial-inline="1"]');
      if (ctxChip) {
        triggerChipEffect("vial", ctxChip, e.clientX, e.clientY);
      }
    }

    function findPrimaryComposer() {
      const cards = document.querySelectorAll(COMPOSER_SELECTOR);
      for (const card of cards) {
        if (!card.querySelector || !card.querySelector(EDITOR_SELECTOR)) continue;
        const rect = card.getBoundingClientRect();
        if (rect.width > 160 && rect.height > 40) return card;
      }
      return null;
    }

    function resolveContextMetrics() {
      const m = latestMetrics;
      const used = m && typeof m.ctxUsed === "number" ? Math.max(0, m.ctxUsed) : 0;
      const max =
        m && typeof m.ctxMax === "number" && m.ctxMax > 0 ? m.ctxMax : DEFAULT_CTX_LIMIT;
      const rawPct =
        m && typeof m.ctxPct === "number"
          ? m.ctxPct
          : max > 0
            ? (used / max) * 100
            : 0;
      const pct = Math.max(0, Math.min(100, rawPct));
      return {
        used,
        max,
        pct,
        tps: m && typeof m.tps === "number" ? m.tps : null,
        ttftSec: m && typeof m.ttftSec === "number" ? m.ttftSec : null,
        cacheHitPct: m && typeof m.cacheHitPct === "number" ? m.cacheHitPct : null,
        model: (m && m.model) || "",
      };
    }

    function getVialPalette(pct) {
      const p = PRESETS[opts.preset] || PRESETS.aurora;
      if (pct >= 80) {
        return {
          main: "#fb7185",
          dim: "rgba(244, 63, 94, 0.48)",
          glow: "rgba(244, 63, 94, 0.45)",
        };
      }
      if (pct >= 50) {
        return {
          main: "#fbbf24",
          dim: "rgba(245, 158, 11, 0.45)",
          glow: "rgba(251, 191, 36, 0.42)",
        };
      }
      return {
        main: p.accentPrimary,
        dim: `${p.accentPrimary}66`,
        glow: p.sendGlow,
      };
    }

    function removeAllVials() {
      document.querySelectorAll(`[${VIAL_ATTR}]`).forEach((el) => {
        if (el.parentNode) el.parentNode.removeChild(el);
      });
      document.querySelectorAll(`[${INLINE_VIAL_ATTR}]`).forEach((el) => {
        if (el.parentNode) el.parentNode.removeChild(el);
      });
      document.querySelectorAll(`[${INLINE_METRIC_ATTR}]`).forEach((el) => {
        if (el.parentNode) el.parentNode.removeChild(el);
      });
      document.querySelectorAll('[data-agyt-xmas-vial-inline="1"]').forEach((el) => {
        el.removeAttribute("data-agyt-xmas-vial-inline");
      });
      document.querySelectorAll("[data-agyt-xmas-metric-inline]").forEach((el) => {
        el.removeAttribute("data-agyt-xmas-metric-inline");
      });
      vialHoverAnchor = null;
      if (vialTipEl) vialTipEl.classList.remove("is-open");
    }

    function findDockMetricChips() {
      const dock = document.getElementById("agy-toolkit-footer-dock");
      if (!dock || dock.style?.display === "none") {
        return { dockMetricsVisible: false, tpsChip: null, cacheChip: null, ctxChip: null };
      }
      const metricsPill = dock.querySelector ? dock.querySelector(".agyt-metrics") : null;
      if (!metricsPill || metricsPill.style?.display === "none") {
        return { dockMetricsVisible: false, tpsChip: null, cacheChip: null, ctxChip: null };
      }

      const chips = metricsPill.querySelectorAll
        ? Array.from(metricsPill.querySelectorAll(".agyt-chip"))
        : [];
      const nonCtxChips = chips.filter((c) => c.getAttribute("data-agyt-ctx-chip") !== "1");
      const tpsChip =
        metricsPill.querySelector('[data-agyt-tps-chip="1"]') ||
        (nonCtxChips.length >= 2 ? nonCtxChips[0] : null);
      const cacheChip =
        metricsPill.querySelector('[data-agyt-cache-chip="1"]') ||
        (nonCtxChips.length >= 2 ? nonCtxChips[1] : null);
      const ctxChip = metricsPill.querySelector('[data-agyt-ctx-chip="1"]') || chips[2] || null;
      return {
        dockMetricsVisible: true,
        tpsChip: tpsChip && tpsChip.style?.display !== "none" ? tpsChip : null,
        cacheChip: cacheChip && cacheChip.style?.display !== "none" ? cacheChip : null,
        ctxChip: ctxChip && ctxChip.style?.display !== "none" ? ctxChip : null,
      };
    }

    function syncInlineMetricIcon(chip, kind, enabled, setup) {
      if (!chip) return;
      if (!enabled) {
        chip.removeAttribute("data-agyt-xmas-metric-inline");
        const old = chip.querySelector ? chip.querySelector(`[${INLINE_METRIC_ATTR}="${kind}"]`) : null;
        if (old && old.parentNode) old.parentNode.removeChild(old);
        return;
      }
      chip.setAttribute("data-agyt-xmas-metric-inline", kind);
      let wrap = chip.querySelector ? chip.querySelector(`[${INLINE_METRIC_ATTR}="${kind}"]`) : null;
      if (!wrap) {
        wrap = markSafe(document.createElement("span"));
        wrap.setAttribute(INLINE_METRIC_ATTR, kind);
        wrap.className = "agyt-xmas-inline-metric";
        const uid = Math.random().toString(36).slice(2, 8);
        wrap.innerHTML = kind === "tps" ? buildSpeedStarSvgMarkup(uid) : buildCacheTreeSvgMarkup(uid);
        chip.insertBefore(wrap, chip.firstChild || null);
      }
      if (setup) setup(wrap);
    }

    function renderVialTooltip(anchor) {
      if (!vialTipEl || !anchor) return;
      const cm = resolveContextMetrics();
      const remain = Math.max(0, cm.max - cm.used);
      const title = opts.chinese ? "512K 圣诞上下文雪景瓶" : "512K Snow-Globe Context Vial";
      const usedLabel = opts.chinese ? "当前占用" : "Used";
      const remainLabel = opts.chinese ? "剩余容量" : "Remaining";
      const cacheLabel = opts.chinese ? "缓存命中" : "Cache hit";
      const speedLabel = opts.chinese ? "生成速度" : "Speed";
      const ttftLabel = opts.chinese ? "首字延迟" : "First token";
      vialTipEl.innerHTML = `
        <div class="agyt-xmas-vtip-head">
          <span>❄️ ${title}</span>
          <span style="color:var(--agyt-xmas-gold)">${cm.pct.toFixed(1)}%</span>
        </div>
        <div class="agyt-xmas-vtip-row"><span>${usedLabel}</span><strong>${formatTokens(cm.used)} / ${formatTokens(cm.max)}</strong></div>
        <div class="agyt-xmas-vtip-row"><span>${remainLabel}</span><strong>${formatTokens(remain)}</strong></div>
        ${cm.cacheHitPct !== null ? `<div class="agyt-xmas-vtip-row"><span>${cacheLabel}</span><strong>${cm.cacheHitPct.toFixed(1)}%</strong></div>` : ""}
        ${cm.tps !== null ? `<div class="agyt-xmas-vtip-row"><span>${speedLabel}</span><strong>${cm.tps.toFixed(1)} tok/s</strong></div>` : ""}
        ${cm.ttftSec !== null ? `<div class="agyt-xmas-vtip-row"><span>${ttftLabel}</span><strong>${cm.ttftSec.toFixed(2)}s</strong></div>` : ""}
      `;
      const r = anchor.getBoundingClientRect();
      const tipW = 220;
      const left = Math.max(12, Math.min((window.innerWidth || 1000) - tipW - 12, r.left + r.width / 2 - tipW / 2));
      const top = Math.max(12, r.top - 126);
      vialTipEl.style.left = Math.round(left) + "px";
      vialTipEl.style.top = Math.round(top) + "px";
      vialTipEl.classList.add("is-open");
    }

    function hasRealContextMetrics() {
      const m = latestMetrics;
      if (!m || typeof m !== "object") return false;
      const hasUsed = typeof m.ctxUsed === "number" && Number.isFinite(m.ctxUsed) && m.ctxUsed > 0;
      const hasPct = typeof m.ctxPct === "number" && Number.isFinite(m.ctxPct) && m.ctxPct > 0;
      return hasUsed || hasPct;
    }

    function isHostMetricsOnline() {
      return lastHostSyncAt > 0 && Date.now() - lastHostSyncAt <= HOST_OFFLINE_MS;
    }

    function syncContextVials() {
      const { dockMetricsVisible, tpsChip, cacheChip, ctxChip } = findDockMetricChips();
      const online = isHostMetricsOnline();
      const m = latestMetrics && typeof latestMetrics === "object" ? latestMetrics : null;

      // 同步速度（圣诞流星）与缓存命中（积雪小圣诞树）微雕图标，与 512K 雪景瓶保持统一画风
      const showSpeedIcon = Boolean(online && dockMetricsVisible && tpsChip);
      const showCacheIcon = Boolean(online && dockMetricsVisible && cacheChip);
      syncInlineMetricIcon(tpsChip, "tps", showSpeedIcon, (wrap) => {
        wrap.classList.toggle("is-thinking", isThinking);
      });
      syncInlineMetricIcon(cacheChip, "cache", showCacheIcon, (wrap) => {
        const pct = m && typeof m.cacheHitPct === "number" && Number.isFinite(m.cacheHitPct) ? m.cacheHitPct : 80;
        if (pct >= 80) {
          wrap.style.setProperty("--cache-tree-top", "#6ee7b7");
          wrap.style.setProperty("--cache-tree-mid", "#10b981");
          wrap.style.setProperty("--cache-tree-deep", "#047857");
          wrap.style.setProperty("--cache-glow", "rgba(52, 211, 153, 0.46)");
        } else {
          wrap.style.setProperty("--cache-tree-top", "#bae6fd");
          wrap.style.setProperty("--cache-tree-mid", "#38bdf8");
          wrap.style.setProperty("--cache-tree-deep", "#0369a1");
          wrap.style.setProperty("--cache-glow", "rgba(125, 211, 252, 0.44)");
        }
      });

      // 512K 雪景水瓶与用量胶囊强绑定：未开启用量胶囊、无实时用量或工具箱离线时均不单独渲染
      if (!opts.contextVial || !online || !hasRealContextMetrics() || !dockMetricsVisible || !ctxChip) {
        document.querySelectorAll(`[${VIAL_ATTR}]`).forEach((el) => {
          if (el.parentNode) el.parentNode.removeChild(el);
        });
        document.querySelectorAll(`[${INLINE_VIAL_ATTR}]`).forEach((el) => {
          if (el.parentNode) el.parentNode.removeChild(el);
        });
        document.querySelectorAll('[data-agyt-xmas-vial-inline="1"]').forEach((el) => {
          el.removeAttribute("data-agyt-xmas-vial-inline");
        });
        vialHoverAnchor = null;
        if (vialTipEl) vialTipEl.classList.remove("is-open");
        return;
      }

      const cm = resolveContextMetrics();
      const pal = getVialPalette(cm.pct);
      const pctText = `${Math.round(cm.pct)}%`;
      const capText =
        cm.used > 0
          ? `${formatTokens(cm.used)}/${formatTokens(cm.max)}`
          : formatTokens(cm.max);
      const sig = `${opts.preset}:${pctText}:${capText}:${opts.chinese}`;

      document.querySelectorAll(`[${VIAL_ATTR}]`).forEach((el) => {
        if (el.parentNode) el.parentNode.removeChild(el);
      });
      ctxChip.setAttribute("data-agyt-xmas-vial-inline", "1");
      let inlineVial = ctxChip.querySelector(`[${INLINE_VIAL_ATTR}]`);
      if (!inlineVial) {
        inlineVial = markSafe(document.createElement("span"));
        inlineVial.setAttribute(INLINE_VIAL_ATTR, "1");
        inlineVial.className = "agyt-xmas-inline-vial";
        const clipId = "agyt-xmas-vclip-" + Math.random().toString(36).slice(2, 8);
        inlineVial.innerHTML = buildVialSvgMarkup(clipId);
        ctxChip.insertBefore(inlineVial, ctxChip.firstChild || null);
      }
      inlineVial.style.setProperty("--vial-color", pal.main);
      inlineVial.style.setProperty("--vial-color-dim", pal.dim);
      inlineVial.style.setProperty("--vial-glow", pal.glow);
      lastVialRenderSig = sig;
    }

    function stepVialWaves(dt) {
      if (!opts.contextVial) return;
      const cm = resolveContextMetrics();
      const fillRatio = Math.max(0.1, Math.min(0.96, cm.pct / 100));
      const baseY = 23.2 - fillRatio * 14.2;
      const baseAmp = isThinking ? 1.35 : 0.65;
      vialSlosh *= Math.pow(0.22, dt);
      const amp = reducedMotion() ? 0.25 : Math.min(2.6, baseAmp + vialSlosh * 0.55);
      vialPhase += dt * (isThinking ? 4.4 : 2.3);

      const y1a = baseY + Math.sin(vialPhase) * amp;
      const y1b = baseY + Math.sin(vialPhase + 2.1) * amp;
      const y1c = baseY + Math.sin(vialPhase + 4.2) * amp;
      const frontPath = `M 2 ${y1a.toFixed(2)} Q 7.5 ${y1b.toFixed(2)} 11 ${y1c.toFixed(2)} T 20 ${y1a.toFixed(2)} L 20 26 L 2 26 Z`;

      const y2a = baseY - 0.6 + Math.cos(vialPhase * 0.85) * (amp * 0.8);
      const y2b = baseY - 0.6 + Math.cos(vialPhase * 0.85 + 2.0) * (amp * 0.8);
      const backPath = `M 2 ${y2a.toFixed(2)} Q 11 ${y2b.toFixed(2)} 20 ${y2a.toFixed(2)} L 20 26 L 2 26 Z`;

      const vials = document.querySelectorAll(`[${VIAL_ATTR}], [${INLINE_VIAL_ATTR}]`);
      for (const v of vials) {
        const front = v.querySelector(".agyt-xmas-vial-wave-front");
        const back = v.querySelector(".agyt-xmas-vial-wave-back");
        if (front) front.setAttribute("d", frontPath);
        if (back) back.setAttribute("d", backPath);
      }
    }

    function isHomeEmptyScreen() {
      if (!opts.homeDashboard) return false;
      const card = findPrimaryComposer();
      if (!card) return false;
      if ((window.innerHeight || 0) < 500) return false;
      if (document.querySelector(CHAT_CONTENT_SELECTOR)) return false;
      return true;
    }

    function getGreetingText() {
      const h = new Date().getHours();
      if (opts.chinese) {
        if (h < 6) return "圣诞夜深了，准备构建什么？🎄";
        if (h < 12) return "冬日早安，准备构建什么？🎄";
        if (h < 18) return "午后好，准备构建什么？❄️";
        return "圣诞夜好，准备构建什么？🎄";
      }
      if (h < 12) return "Good morning, ready to build? 🎄";
      if (h < 18) return "Good afternoon, ready to build? ❄️";
      return "Merry evening, ready to build? 🎄";
    }

    function renderHomeDashboard(force) {
      if (!homeEl) return;
      const visible = isHomeEmptyScreen();
      if (!visible) {
        homeEl.classList.remove("is-visible");
        document.documentElement.removeAttribute("data-agyt-xmas-home");
        return;
      }

      const card = findPrimaryComposer();
      if (card) {
        const rect = card.getBoundingClientRect();
        const centerX = rect.left + rect.width / 2;
        const cardWidth = Math.max(
          Math.min(rect.width + 80, 760),
          Math.min(680, Math.max(320, (window.innerWidth || 1000) - 96))
        );
        const topSpace = Math.max(66, rect.top - 56);
        const centerY = Math.max(185, Math.min(topSpace * 0.56, rect.top - 180));
        homeEl.style.left = Math.round(centerX) + "px";
        homeEl.style.top = Math.round(centerY) + "px";
        homeEl.style.width = Math.round(cardWidth) + "px";
      }

      homeEl.classList.add("is-visible");
      homeEl.classList.toggle("is-collapsed", homeCollapsed);
      document.documentElement.setAttribute("data-agyt-xmas-home", "1");

      const sum = latestHomeSummary;
      const rangeKey =
        homeRange === "7d" ? "r7d" : homeRange === "all" ? "rall" : "r30d";
      const stats = sum ? sum[rangeKey] : null;
      const sig = JSON.stringify([
        opts.preset,
        opts.chinese,
        homeRange,
        homeCollapsed,
        sum ? sum.updatedAt : "none",
        stats ? stats.totalTokens : 0,
        stats ? stats.totalCalls : 0,
      ]);
      if (!force && sig === lastHomeRenderSig) return;
      lastHomeRenderSig = sig;

      const p = PRESETS[opts.preset] || PRESETS.aurora;
      const zh = opts.chinese;
      const cells =
        stats && Array.isArray(stats.heatmap) && stats.heatmap.length
          ? stats.heatmap
          : Array.from({ length: 98 }, (_, idx) => ({
              date: "",
              tokens: 0,
              calls: 0,
              level: idx % 17 === 0 ? 1 : 0,
            }));

      const heatmapHtml = cells
        .map((c) => {
          const tip = c.date
            ? `${c.date} · ${formatTokens(c.tokens)} tokens · ${c.calls}${zh ? " 次" : " calls"}`
            : "";
          return `<span class="agyt-xmas-heat-cell" data-lvl="${c.level || 0}" title="${escapeHtml(tip)}"></span>`;
        })
        .join("");

      const streak = stats ? stats.streakDays : 0;
      const peak = (stats && stats.peakHourLabel) || "--:--";
      const convCount = stats ? stats.conversationCount : 0;
      const cacheRate = stats ? Number(stats.cacheHitRate || 0).toFixed(1) : "0.0";
      const todayTok = formatTokens(stats ? stats.todayTokens : 0);
      const todayCalls = stats ? stats.todayCalls : 0;

      const topModels =
        stats && Array.isArray(stats.topModels) && stats.topModels.length
          ? stats.topModels
          : [{ model: zh ? "等待新对话" : "Ready for new chat", tokens: 0, calls: 0, sharePct: 0 }];

      const modelsHtml = topModels
        .map((m, idx) => {
          const barGrad = p.bars[idx % p.bars.length];
          const w = Math.max(m.tokens > 0 ? 6 : 0, Math.min(100, Number(m.sharePct) || 0));
          return `<div class="agyt-xmas-model-row">
            <div class="agyt-xmas-model-meta">
              <span class="agyt-xmas-model-name" title="${escapeHtml(m.model)}">✦ ${escapeHtml(m.model)}</span>
              <span class="agyt-xmas-model-val">${Number(m.sharePct || 0).toFixed(0)}% · ${formatTokens(m.tokens)}</span>
            </div>
            <div class="agyt-xmas-bar-track">
              <div class="agyt-xmas-bar-fill" style="width:${w}%;background:${barGrad}"></div>
            </div>
          </div>`;
        })
        .join("");

      homeEl.innerHTML = `<div class="agyt-xmas-home-card">
        <div class="agyt-xmas-home-head">
          <div class="agyt-xmas-home-title-wrap">
            <div class="agyt-xmas-home-greeting">${escapeHtml(getGreetingText())}</div>
            <div class="agyt-xmas-home-badge">
              <span class="agyt-xmas-home-badge-dot"></span>
              <span>CHRISTMAS PRISM · WORKSPACE READY</span>
            </div>
          </div>
          <div class="agyt-xmas-home-controls">
            <button type="button" class="agyt-xmas-range-btn ${homeRange === "7d" ? "is-active" : ""}" data-range="7d">${zh ? "7天" : "7D"}</button>
            <button type="button" class="agyt-xmas-range-btn ${homeRange === "30d" ? "is-active" : ""}" data-range="30d">${zh ? "30天" : "30D"}</button>
            <button type="button" class="agyt-xmas-range-btn ${homeRange === "all" ? "is-active" : ""}" data-range="all">${zh ? "全部" : "All"}</button>
            <button type="button" class="agyt-xmas-range-btn" data-toggle-fold="1">${homeCollapsed ? (zh ? "展开" : "Expand") : (zh ? "收起" : "Hide")}</button>
          </div>
        </div>
        <div class="agyt-xmas-home-body">
          <div>
            <div class="agyt-xmas-section-head">
              <span>${zh ? "活跃轨迹（近 14 周）" : "Activity Matrix (14 Weeks)"}</span>
              <span>${zh ? "缓存命中" : "Cache"} ${cacheRate}%</span>
            </div>
            <div class="agyt-xmas-heatmap">${heatmapHtml}</div>
          </div>
          <div>
            <div class="agyt-xmas-section-head">
              <span>${zh ? "主力模型分布" : "Top Models"}</span>
              <span>${zh ? "占比 · Tokens" : "Share · Tokens"}</span>
            </div>
            <div class="agyt-xmas-model-list">${modelsHtml}</div>
            <div class="agyt-xmas-home-today">
              <span>❄️ ${zh ? `今日 ${todayTok} · ${todayCalls} 次` : `Today ${todayTok} · ${todayCalls} calls`}</span>
            </div>
          </div>
        </div>
        <div class="agyt-xmas-home-foot">
          <span>${zh ? `连续活跃 ${streak} 天 · 高峰时段 ${peak} · 共 ${convCount} 个会话` : `${streak}d streak · Peak ${peak} · ${convCount} chats`}</span>
          <span>${sum && sum.updatedAt ? `${zh ? "同步于" : "Synced"} ${escapeHtml(sum.updatedAt)}` : ""}</span>
        </div>
      </div>`;

      homeEl.querySelectorAll("[data-range]").forEach((btn) => {
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          const nextR = btn.getAttribute("data-range");
          if (nextR && nextR !== homeRange) {
            homeRange = nextR;
            renderHomeDashboard(true);
          }
        });
      });
      const foldBtn = homeEl.querySelector("[data-toggle-fold]");
      if (foldBtn) {
        foldBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          homeCollapsed = !homeCollapsed;
          renderHomeDashboard(true);
        });
      }
    }

    function formatChineseQuotaText(raw) {
      let s = String(raw || "");
      const pctMatch = /^(\s*)(\d{1,3})%\s*left(\s*)$/i.exec(s);
      if (pctMatch) {
        return `${pctMatch[1]}剩余 ${pctMatch[2]}%${pctMatch[3]}`;
      }
      const resetMatch = /^(\s*)Resets?\s+in\s+(.+?)(\s*)$/i.exec(s);
      if (resetMatch) {
        const body = resetMatch[2]
          .replace(/(\d+)\s*d\b/gi, "$1天")
          .replace(/(\d+)\s*h\b/gi, "$1小时")
          .replace(/(\d+)\s*m\b/gi, "$1分钟")
          .replace(/(\d+)\s*s\b/gi, "$1秒")
          .replace(/\s+/g, "");
        return `${resetMatch[1]}${body}后重置${resetMatch[3]}`;
      }
      return s;
    }

    function polishQuotaTexts(root) {
      if (!opts.chinese || !root || typeof document.createTreeWalker !== "function") return;
      const walker = document.createTreeWalker(root, 4);
      let node = walker.nextNode();
      while (node) {
        const parent = node.parentElement;
        if (!parent || parent.getAttribute("data-agyt-xmas") !== "1") {
          const cur = node.nodeValue || "";
          const next = formatChineseQuotaText(cur);
          if (next !== cur) {
            if (!polishedTextNodes.has(node)) {
              polishedTextNodes.set(node, cur);
            }
            node.nodeValue = next;
          }
        }
        node = walker.nextNode();
      }
    }

    function restorePolishedTexts() {
      for (const [node, orig] of polishedTextNodes.entries()) {
        try {
          if (node) node.nodeValue = orig;
        } catch {}
      }
      polishedTextNodes.clear();
    }

    function getQuotaBarStyle(pct) {
      const p = PRESETS[opts.preset] || PRESETS.aurora;
      if (pct <= 20) {
        return {
          bg: "linear-gradient(90deg, #e11d48, #fb7185)",
          glow: "0 0 10px rgba(244, 63, 94, 0.45)",
        };
      }
      if (pct <= 50) {
        return {
          bg: "linear-gradient(90deg, #d97706, #fbbf24, #fde68a)",
          glow: "0 0 10px rgba(251, 191, 36, 0.42)",
        };
      }
      return {
        bg: `linear-gradient(90deg, ${p.accentPrimary}, ${p.accentIce})`,
        glow: `0 0 10px ${p.sendGlow}`,
      };
    }

    function enhanceModelMenu(panel) {
      panel.setAttribute("data-agyt-xmas-menu", "model");
      if (!panel.querySelectorAll) return;
      const nodes = Array.from(panel.querySelectorAll("div, section, footer, a, button"));
      let bestUpsell = null;
      let bestLen = Infinity;
      for (const el of nodes) {
        if (!el || el === panel || el.getAttribute("data-agyt-xmas") === "1") continue;
        const txt = (el.textContent || "").trim();
        if (!txt || txt.length > 180) continue;
        if (!/(Upgrade to AI Ultra|Higher limits on AI Ultra|Google AI Pro)/i.test(txt)) continue;
        if (/(查看用量明细|View\s*usage|Gemini|Claude|Orchestrator)/i.test(txt)) continue;
        if (el.querySelector && el.querySelector('[role="menuitem"], [role="option"]')) continue;
        // 优先选中包裹整个推广卡片（含标题与按钮）的最紧凑容器
        if (
          /(Google AI Pro|Higher limits)/i.test(txt) &&
          /Upgrade/i.test(txt) &&
          txt.length < bestLen
        ) {
          bestUpsell = el;
          bestLen = txt.length;
        }
      }
      if (!bestUpsell) {
        for (const el of nodes) {
          const txt = (el.textContent || "").trim();
          if (
            /Upgrade to AI Ultra/i.test(txt) &&
            txt.length < 80 &&
            !(el.querySelector && el.querySelector('[role="menuitem"], [role="option"]'))
          ) {
            const p = el.parentElement;
            const pTxt = p && p !== panel ? (p.textContent || "").trim() : "";
            bestUpsell =
              p &&
              p !== panel &&
              pTxt.length <= 160 &&
              !/(查看用量明细|View\s*usage|Gemini|Claude)/i.test(pTxt)
                ? p
                : el;
            break;
          }
        }
      }
      if (bestUpsell) {
        bestUpsell.setAttribute("data-agyt-xmas-upsell", "1");
        const prev = bestUpsell.previousElementSibling;
        if (prev && prev !== panel) {
          const prevTxt = (prev.textContent || "").trim();
          const prevRect = prev.getBoundingClientRect ? prev.getBoundingClientRect() : null;
          if (!prevTxt && (!prevRect || prevRect.height <= 4)) {
            prev.setAttribute("data-agyt-xmas-upsell", "1");
          }
        }
      }
    }

    function enhanceUsageMenu(panel) {
      panel.setAttribute("data-agyt-xmas-menu", "usage");
      polishQuotaTexts(panel);
      if (!panel.querySelectorAll) return;

      const allEls = Array.from(panel.querySelectorAll("div, section"));
      // 1. 识别模型家族分组块，套上光学卡片容器感
      for (const el of allEls) {
        if (!el || el === panel || el.getAttribute("data-agyt-xmas") === "1") continue;
        const txt = (el.textContent || "").trim();
        const hasGemini = /(Gemini\s*模型|Gemini\s*Models)/i.test(txt);
        const hasClaude = /(Claude\s*与\s*GPT\s*模型|Claude\s*(&|and)\s*GPT)/i.test(txt);
        if (hasGemini !== hasClaude && /(周限额|Weekly|5\s*小时限额|5-?hour)/i.test(txt)) {
          // 仅标记外层独立分组块（跳过嵌套子项）
          if (!el.parentElement || el.parentElement.getAttribute("data-agyt-xmas-usage-group") !== "1") {
            el.setAttribute("data-agyt-xmas-usage-group", "1");
          }
        }
      }

      // 2. 为每一条限额行（周限额 / 5 小时限额）注入发光可视化进度条
      const pctRegex = /(?:剩余\s*(\d{1,3})%|(\d{1,3})%\s*left)/i;
      for (const el of allEls) {
        if (!el || el === panel || el.getAttribute("data-agyt-xmas") === "1") continue;
        const txt = (el.textContent || "").trim();
        if (txt.length > 90) continue;
        if (!/(周限额|Weekly\s*limit|5\s*小时限额|5-?hour\s*limit)/i.test(txt)) continue;
        const m = pctRegex.exec(txt);
        if (!m) continue;
        // 避免同时在父子节点重复插入：要求子节点中不再完整包含“标题+百分比”
        const childHasBoth = Array.from(el.children || []).some((ch) => {
          if (ch.getAttribute("data-agyt-xmas") === "1") return false;
          const ct = ch.textContent || "";
          return /(周限额|Weekly\s*limit|5\s*小时限额|5-?hour\s*limit)/i.test(ct) && pctRegex.test(ct);
        });
        if (childHasBoth) continue;

        const pct = Math.max(0, Math.min(100, Number(m[1] || m[2] || 0)));
        const barStyle = getQuotaBarStyle(pct);
        let bar = Array.from(el.children || []).find((ch) =>
          (ch.className || "").includes("agyt-xmas-quota-bar")
        );
        if (!bar) {
          bar = markSafe(document.createElement("div"));
          bar.className = "agyt-xmas-quota-bar";
          const fill = markSafe(document.createElement("div"));
          fill.className = "agyt-xmas-quota-fill";
          bar.appendChild(fill);
          el.appendChild(bar);
        }
        const fillEl = bar.firstElementChild || (bar.children && bar.children[0]);
        if (fillEl) {
          fillEl.style.width = `${pct}%`;
          fillEl.style.background = barStyle.bg;
          fillEl.style.boxShadow = barStyle.glow;
        }
      }
    }

    function markMenuHost(panel) {
      let cur = panel.parentElement;
      for (let depth = 0; depth < 3 && cur && cur !== document.body; depth++) {
        const cs = window.getComputedStyle ? window.getComputedStyle(cur) : null;
        if (
          cur.hasAttribute?.("data-radix-popper-content-wrapper") ||
          (cs && (cs.position === "fixed" || cs.position === "absolute"))
        ) {
          cur.setAttribute("data-agyt-xmas-menu-host", "1");
          break;
        }
        cur = cur.parentElement;
      }
    }

    function findFloatingPanelFromAnchor(node) {
      let cur = node;
      let best = null;
      for (let depth = 0; depth < 7 && cur && cur !== document.body; depth++) {
        const rect = cur.getBoundingClientRect ? cur.getBoundingClientRect() : null;
        if (rect && rect.width >= 160 && rect.width <= 560 && rect.height >= 90 && rect.height <= 740) {
          best = cur;
          const cs = window.getComputedStyle ? window.getComputedStyle(cur) : null;
          if (cs && (cs.position === "fixed" || cs.position === "absolute")) {
            return cur;
          }
        }
        cur = cur.parentElement;
      }
      return best;
    }

    function enhanceFloatingMenus() {
      if (!active) return;
      const selector =
        '[role="menu"], [role="listbox"], [role="dialog"], [data-radix-popper-content-wrapper] > *, [data-floating-ui-portal] > *, [data-state="open"]';
      const candidates = new Set(document.querySelectorAll(selector));

      // 兜底发现：兼容不使用 role="menu" 的自定义浮动弹窗
      for (const el of document.querySelectorAll("div, section")) {
        if (!el || el.getAttribute("data-agyt-xmas") === "1") continue;
        if (el.children && el.children.length > 4) continue;
        const txt = (el.textContent || "").trim();
        if (!txt || txt.length > 80) continue;
        if (/^(查看用量明细|View\s*usage|Upgrade to AI Ultra|周限额|Weekly\s*limit|5\s*小时限额|5-?hour\s*limit)$/i.test(txt)) {
          const panel = findFloatingPanelFromAnchor(el);
          if (panel) candidates.add(panel);
        }
      }

      for (const el of candidates) {
        if (!el || el.getAttribute("data-agyt-xmas") === "1") continue;
        if (el.id && el.id.startsWith("agy-toolkit-")) continue;
        const rect = el.getBoundingClientRect ? el.getBoundingClientRect() : null;
        if (rect && (rect.width < 150 || rect.width > 560 || rect.height < 90)) continue;
        const txt = el.textContent || "";
        if (!txt) continue;

        const isUsage =
          /(周限额|Weekly\s*limit|5\s*小时限额|5-?hour\s*limit)/i.test(txt) &&
          /(?:剩余\s*\d{1,3}%|\d{1,3}%\s*left|Resets?\s+in|后重置)/i.test(txt) &&
          !/(查看用量明细|View\s*usage)/i.test(txt);

        const isModel =
          /(查看用量明细|View\s*usage|Upgrade to AI Ultra)/i.test(txt) &&
          /(Gemini|Claude|Orchestrator)/i.test(txt);

        if (isUsage) {
          enhanceUsageMenu(el);
        } else if (isModel) {
          enhanceModelMenu(el);
        }
      }
    }

    function clearSidebarMarkers() {
      document
        .querySelectorAll(
          "[data-agyt-xmas-sidebar], [data-agyt-xmas-sidebar-surface], [data-agyt-xmas-new-chat], [data-agyt-xmas-active-conv]"
        )
        .forEach((el) => {
          el.removeAttribute("data-agyt-xmas-sidebar");
          el.removeAttribute("data-agyt-xmas-sidebar-surface");
          el.removeAttribute("data-agyt-xmas-new-chat");
          el.removeAttribute("data-agyt-xmas-active-conv");
        });
    }

    function scheduleMenuScan() {
      if (menuScanScheduled || !active) return;
      menuScanScheduled = true;
      const run = () => {
        menuScanScheduled = false;
        enhanceFloatingMenus();
      };
      if (typeof window.requestAnimationFrame === "function") {
        window.requestAnimationFrame(run);
      } else {
        setTimeout(run, 16);
      }
    }

    function enhanceComposerButtons(card) {
      if (!card || !card.querySelector) return;
      const footer = card.querySelector(FOOTER_SELECTOR);
      if (!footer) return;

      const leftGroup = footer.firstElementChild;
      if (leftGroup && leftGroup.querySelectorAll) {
        const leftBtns = Array.from(leftGroup.querySelectorAll("button"));
        const plusBtn = leftBtns.find((b) => {
          if (b.getAttribute("data-agyt-xmas") === "1") return false;
          if (b.getAttribute("data-testid") === "model-selector-trigger") return false;
          if (b.closest && b.closest("#agy-toolkit-footer-dock, [data-agyt-quick-phrases]")) return false;
          const label = (b.getAttribute("aria-label") || b.title || "").trim();
          const txt = (b.textContent || "").trim();
          return txt === "+" || /add|attach|plus|upload|添加|附件|上传/i.test(label) || (!txt && b === leftBtns[0]);
        });
        if (plusBtn) plusBtn.setAttribute("data-agyt-xmas-plus", "1");
      }

      const rightGroup = footer.lastElementChild;
      if (rightGroup && rightGroup !== leftGroup && rightGroup.querySelectorAll) {
        const rightBtns = Array.from(rightGroup.querySelectorAll("button"));
        const sendIdx = rightBtns.findIndex((b) => {
          const tid = b.getAttribute("data-testid") || "";
          return tid === "input-send-button" || tid === "input-cancel-button";
        });
        const micBtn = rightBtns.find((b, idx) => {
          if (b.getAttribute("data-agyt-xmas") === "1") return false;
          const tid = b.getAttribute("data-testid") || "";
          if (tid === "input-send-button" || tid === "input-cancel-button") return false;
          const label = (b.getAttribute("aria-label") || b.title || "").trim();
          const txt = (b.textContent || "").trim();
          if (/voice|mic|dictat|speech|语音|麦克风/i.test(label)) return true;
          return !txt && sendIdx > 0 && idx === sendIdx - 1;
        });
        if (micBtn) micBtn.setAttribute("data-agyt-xmas-mic", "1");
      }
    }

    function cleanupEnhancedMenus() {
      restorePolishedTexts();
      clearSidebarMarkers();
      document.querySelectorAll(".agyt-xmas-quota-bar").forEach((el) => {
        if (el.parentNode) el.parentNode.removeChild(el);
      });
      document
        .querySelectorAll(
          "[data-agyt-xmas-menu], [data-agyt-xmas-menu-host], [data-agyt-xmas-upsell], [data-agyt-xmas-usage-group], [data-agyt-xmas-plus], [data-agyt-xmas-mic]"
        )
        .forEach((el) => {
          el.removeAttribute("data-agyt-xmas-menu");
          el.removeAttribute("data-agyt-xmas-menu-host");
          el.removeAttribute("data-agyt-xmas-upsell");
          el.removeAttribute("data-agyt-xmas-usage-group");
          el.removeAttribute("data-agyt-xmas-plus");
          el.removeAttribute("data-agyt-xmas-mic");
        });
    }

    function syncComposerStageRect() {
      if (!stageEl) return;
      const card = findPrimaryComposer();
      if (!card) {
        stageEl.classList.remove("is-visible");
        renderHomeDashboard(false);
        return;
      }
      if (card !== observedCard) {
        if (resizeObserver && observedCard) {
          try {
            resizeObserver.unobserve(observedCard);
          } catch {}
        }
        observedCard = card;
        if (resizeObserver) {
          try {
            resizeObserver.observe(card);
          } catch {}
        }
      }
      const rect = card.getBoundingClientRect();
      const cs = window.getComputedStyle ? window.getComputedStyle(card) : null;
      const radius = cs ? cs.borderRadius || "16px" : "16px";
      stageEl.style.left = Math.round(rect.left) + "px";
      stageEl.style.top = Math.round(rect.top) + "px";
      stageEl.style.width = Math.round(rect.width) + "px";
      stageEl.style.height = Math.round(rect.height) + "px";
      stageEl.style.borderRadius = radius;
      stageEl.classList.add("is-visible");

      enhanceComposerButtons(card);
      syncContextVials();
      renderHomeDashboard(false);
    }

    function updateThinkingState() {
      const thinking = Boolean(document.querySelector(CANCEL_BTN_SELECTOR));
      if (wasThinking && !thinking) {
        vialSlosh = Math.min(4.8, vialSlosh + 2.4);
      }
      wasThinking = thinking;
      isThinking = thinking;
    }

    function drawStar(c, x, y, r, rot) {
      c.save();
      c.translate(x, y);
      c.rotate(rot);
      c.beginPath();
      for (let i = 0; i < 3; i++) {
        const a = (i * Math.PI) / 3;
        const dx = Math.cos(a) * r;
        const dy = Math.sin(a) * r;
        c.moveTo(-dx, -dy);
        c.lineTo(dx, dy);
      }
      c.stroke();
      c.restore();
    }

    function stepCanvas(dt, now) {
      if (!ctx || !canvasEl) return;
      const w = window.innerWidth || 0;
      const h = window.innerHeight || 0;
      ctx.clearRect(0, 0, w, h);

      const hasSnow = flakes.length > 0;
      const hasBursts = bursts.length > 0;
      const hasMeteors = meteors.length > 0;
      if (!hasSnow && !hasBursts && !hasMeteors) return;

      windForce *= Math.pow(0.08, dt);
      const ambientWind = Math.sin(now / 3600) * 12 + windForce;

      for (let i = 0; i < flakes.length; i++) {
        const f = flakes[i];
        f.phase += f.phaseSpeed * dt;
        const breeze = Math.sin(f.phase) * (f.layer === 0 ? 7 : f.layer === 1 ? 14 : 20);
        const speedScale = reducedMotion() ? 0.35 : 1;
        f.x += (f.vx + breeze + ambientWind * (0.35 + f.layer * 0.35)) * dt * speedScale;
        f.y += f.vy * dt * speedScale;
        f.spin += f.spinSpeed * dt;

        if (f.y > h + 14) {
          f.y = -10;
          f.x = Math.random() * w;
        } else if (f.x < -16) {
          f.x = w + 12;
        } else if (f.x > w + 16) {
          f.x = -12;
        }

        if (f.hero) {
          ctx.save();
          ctx.fillStyle = `rgba(224, 245, 255, ${(f.alpha * 0.45).toFixed(2)})`;
          ctx.beginPath();
          ctx.arc(f.x, f.y, f.r * 1.15, 0, Math.PI * 2);
          ctx.fill();
          ctx.strokeStyle = `rgba(240, 250, 255, ${(f.alpha * 1.35).toFixed(2)})`;
          ctx.lineWidth = 1.05;
          drawStar(ctx, f.x, f.y, f.r * 1.05, f.spin);
          ctx.restore();
        } else if (f.crystalline) {
          ctx.strokeStyle = `rgba(224, 245, 255, ${f.alpha.toFixed(2)})`;
          ctx.lineWidth = 0.9;
          drawStar(ctx, f.x, f.y, f.r * 1.45, f.spin);
        } else {
          ctx.fillStyle = `rgba(240, 248, 255, ${f.alpha.toFixed(2)})`;
          ctx.beginPath();
          ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      for (let i = bursts.length - 1; i >= 0; i--) {
        const b = bursts[i];
        b.life += dt;
        if (b.life >= b.maxLife) {
          bursts.splice(i, 1);
          continue;
        }
        b.vy += (typeof b.gravity === "number" ? b.gravity : 240) * dt;
        const swayOffset = b.sway ? Math.sin(b.life * 6 + (b.phase || 0)) * b.sway : 0;
        b.x += (b.vx + swayOffset) * dt;
        b.y += b.vy * dt;
        const alpha = Math.max(0, 1 - b.life / b.maxLife);
        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.fillStyle = b.color;
        ctx.strokeStyle = b.color;
        if (b.kind === "orb") {
          ctx.beginPath();
          ctx.arc(b.x, b.y, b.size * 0.72, 0, Math.PI * 2);
          ctx.fill();
        } else if (b.star || b.kind === "snow" || b.kind === "star") {
          ctx.lineWidth = b.kind === "snow" ? 1.05 : 1.15;
          drawStar(ctx, b.x, b.y, b.size * 1.25, b.life * (b.kind === "snow" ? 2.6 : 4.2));
        } else {
          ctx.fillRect(Math.round(b.x), Math.round(b.y), b.size, b.size);
        }
        ctx.restore();
      }

      for (let i = meteors.length - 1; i >= 0; i--) {
        const m = meteors[i];
        m.life += dt;
        if (m.life >= m.maxLife) {
          meteors.splice(i, 1);
          continue;
        }
        m.x += m.vx * dt;
        m.y += m.vy * dt;
        const alpha = Math.max(0, 1 - m.life / m.maxLife);
        const speed = Math.hypot(m.vx, m.vy) || 1;
        const tx = m.x - (m.vx / speed) * m.len;
        const ty = m.y - (m.vy / speed) * m.len;
        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.strokeStyle = m.color;
        ctx.lineWidth = 1.9;
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.moveTo(tx, ty);
        ctx.lineTo(m.x, m.y);
        ctx.stroke();
        ctx.fillStyle = "#ffffff";
        ctx.beginPath();
        ctx.arc(m.x, m.y, 1.8, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
    }

    function tick(ts) {
      if (!active) return;
      rafId = window.requestAnimationFrame(tick);
      if (document.hidden) {
        lastTs = ts;
        return;
      }
      const dt = lastTs ? Math.min((ts - lastTs) / 1000, 0.05) : 0.016;
      lastTs = ts;
      const now = Date.now();

      syncComposerStageRect();
      updateThinkingState();
      stepVialWaves(dt);
      stepCanvas(dt, now);
    }

    function onPointerMove(e) {
      if (pointerX > -9000) {
        const dx = e.clientX - pointerX;
        windForce = Math.max(-46, Math.min(46, windForce + dx * 0.28));
      }
      pointerX = e.clientX;
      pointerY = e.clientY;

      if (stageEl && stageEl.classList.contains("is-visible")) {
        const r = stageEl.getBoundingClientRect();
        const inside =
          e.clientX >= r.left - 8 &&
          e.clientX <= r.right + 8 &&
          e.clientY >= r.top - 8 &&
          e.clientY <= r.bottom + 8;
        stageEl.classList.toggle("is-hover", inside && opts.opticalPrism);
        if (inside && sheenEl) {
          sheenEl.style.setProperty("--agyt-mx", Math.round(e.clientX - r.left) + "px");
          sheenEl.style.setProperty("--agyt-my", Math.round(e.clientY - r.top) + "px");
        }
      }
    }

    function onInputActivity(e) {
      const target = e.target;
      if (target && target.closest && target.closest(EDITOR_SELECTOR)) {
        vialSlosh = Math.min(3.0, vialSlosh + 0.35);
      }
    }

    function onResize() {
      resizeCanvas();
      syncComposerStageRect();
    }

    function mountDom() {
      if (!styleEl) {
        styleEl = markSafe(document.createElement("style"));
        styleEl.id = STYLE_ID;
        document.head.appendChild(styleEl);
      }
      if (!auroraEl) {
        auroraEl = markSafe(document.createElement("div"));
        auroraEl.id = AURORA_ID;
        auroraEl.setAttribute("aria-hidden", "true");
        document.body.appendChild(auroraEl);
      }
      if (!canvasEl) {
        canvasEl = markSafe(document.createElement("canvas"));
        canvasEl.id = CANVAS_ID;
        canvasEl.setAttribute("aria-hidden", "true");
        document.body.appendChild(canvasEl);
        ctx = typeof canvasEl.getContext === "function" ? canvasEl.getContext("2d") : null;
      }
      if (!homeEl) {
        homeEl = markSafe(document.createElement("div"));
        homeEl.id = HOME_ID;
        document.body.appendChild(homeEl);
      }
      if (!vialTipEl) {
        vialTipEl = markSafe(document.createElement("div"));
        vialTipEl.id = VIAL_TIP_ID;
        document.body.appendChild(vialTipEl);
      }
      if (!stageEl) {
        stageEl = markSafe(document.createElement("div"));
        stageEl.id = STAGE_ID;

        sheenEl = markSafe(document.createElement("div"));
        sheenEl.className = "agyt-xmas-prism-sheen";
        stageEl.appendChild(sheenEl);

        snowcapEl = markSafe(document.createElement("div"));
        snowcapEl.className = "agyt-xmas-snowcap";
        snowcapEl.setAttribute("aria-hidden", "true");
        snowcapEl.innerHTML = buildSnowdriftSvg();
        stageEl.appendChild(snowcapEl);

        frostFrameEl = markSafe(document.createElement("div"));
        frostFrameEl.className = "agyt-xmas-frost-frame";
        frostFrameEl.setAttribute("aria-hidden", "true");
        const leftCorner = markSafe(document.createElement("div"));
        leftCorner.className = "agyt-xmas-frost-corner is-left";
        leftCorner.innerHTML = buildFrostCornerSvg(false);
        const rightCorner = markSafe(document.createElement("div"));
        rightCorner.className = "agyt-xmas-frost-corner is-right";
        rightCorner.innerHTML = buildFrostCornerSvg(true);
        frostFrameEl.appendChild(leftCorner);
        frostFrameEl.appendChild(rightCorner);
        stageEl.appendChild(frostFrameEl);

        document.body.appendChild(stageEl);
      }

      if (!observer && typeof MutationObserver === "function") {
        observer = new MutationObserver((records) => {
          const hasExternalChange =
            !Array.isArray(records) ||
            records.some((r) => {
              const tgt = r && r.target;
              if (tgt && tgt.getAttribute && tgt.getAttribute("data-agyt-xmas") === "1") {
                return false;
              }
              return true;
            });
          if (!hasExternalChange) return;
          syncComposerStageRect();
          scheduleMenuScan();
        });
        observer.observe(document.body, { childList: true, subtree: true });
      }
      if (!resizeObserver && typeof ResizeObserver === "function") {
        resizeObserver = new ResizeObserver(() => {
          syncComposerStageRect();
        });
      }

      window.addEventListener("resize", onResize, { passive: true });
      window.addEventListener("pointermove", onPointerMove, { passive: true });
      document.addEventListener("input", onInputActivity, true);
      document.addEventListener("keydown", onInputActivity, true);
      document.addEventListener("click", onMetricsPillClick, true);
    }

    function applyOptionsToDom() {
      document.documentElement.setAttribute("data-agyt-xmas-preset", opts.preset);
      styleEl.textContent = buildStylesheet(opts);

      auroraEl.style.display = opts.opticalPrism || opts.fairyLights ? "block" : "none";

      if (snowcapEl) snowcapEl.style.display = opts.fairyLights ? "block" : "none";
      if (frostFrameEl) frostFrameEl.style.display = opts.fairyLights ? "block" : "none";
      if (sheenEl) sheenEl.style.display = opts.opticalPrism ? "block" : "none";

      resizeCanvas();
      syncComposerStageRect();
      renderHomeDashboard(true);
      enhanceFloatingMenus();
      clearSidebarMarkers();
    }

    function destroy() {
      active = false;
      menuScanScheduled = false;
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
      if (observer) {
        observer.disconnect();
        observer = null;
      }
      if (resizeObserver) {
        resizeObserver.disconnect();
        resizeObserver = null;
      }
      observedCard = null;
      window.removeEventListener("resize", onResize);
      window.removeEventListener("pointermove", onPointerMove);
      document.removeEventListener("input", onInputActivity, true);
      document.removeEventListener("keydown", onInputActivity, true);
      document.removeEventListener("click", onMetricsPillClick, true);

      cleanupEnhancedMenus();
      removeAllVials();
      for (const el of [styleEl, auroraEl, canvasEl, stageEl, homeEl, vialTipEl]) {
        if (el && el.parentNode) el.parentNode.removeChild(el);
      }
      styleEl = null;
      auroraEl = null;
      canvasEl = null;
      ctx = null;
      stageEl = null;
      snowcapEl = null;
      frostFrameEl = null;
      sheenEl = null;
      homeEl = null;
      vialTipEl = null;
      flakes = [];
      bursts = [];
      meteors = [];
      wasThinking = false;
      isThinking = false;
      lastStyleSig = "";
      lastHomeRenderSig = "";
      lastVialRenderSig = "";
      document.documentElement.removeAttribute("data-agyt-xmas-preset");
      document.documentElement.removeAttribute("data-agyt-xmas-home");
    }

    function markHostOffline() {
      lastHostSyncAt = 0;
      latestMetrics = null;
      removeAllVials();
    }

    function sync(rawOptions) {
      lastHostSyncAt = Date.now();
      const next = normalizeOptions(rawOptions);
      if (rawOptions && Object.prototype.hasOwnProperty.call(rawOptions, "metrics")) {
        latestMetrics = rawOptions.metrics || null;
      }
      if (rawOptions && Object.prototype.hasOwnProperty.call(rawOptions, "homeSummary")) {
        latestHomeSummary = rawOptions.homeSummary || null;
      }

      const styleSig = JSON.stringify(next);
      opts = next;

      if (!next.enabled) {
        destroy();
        return false;
      }

      if (!active) {
        active = true;
        mountDom();
        lastTs = 0;
        if (typeof window.requestAnimationFrame === "function") {
          rafId = window.requestAnimationFrame(tick);
        }
      } else if (styleSig === lastStyleSig) {
        syncComposerStageRect();
        syncContextVials();
        renderHomeDashboard(false);
        return true;
      }

      lastStyleSig = styleSig;
      applyOptionsToDom();
      return true;
    }

    function getState() {
      return {
        version: VERSION,
        active,
        options: { ...opts },
        flakeCount: flakes.length,
        burstCount: bursts.length,
        meteorCount: meteors.length,
        vialSlosh,
        homeVisible: Boolean(homeEl && homeEl.classList.contains("is-visible")),
        vialCount: document.querySelectorAll(`[${VIAL_ATTR}], [${INLINE_VIAL_ATTR}]`).length,
        inlineVialCount: document.querySelectorAll(`[${INLINE_VIAL_ATTR}]`).length,
      };
    }

    return { version: VERSION, sync, markHostOffline, destroy, getState };
  }

  window[GLOBAL_KEY] = createRuntime();
})();
