import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

export type Locale = "zh" | "en";

const STORAGE_KEY = "agy_toolkit_lang";

function detectInitialLocale(): Locale {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === "zh" || saved === "en") return saved;
  } catch {
    // 忽略存储不可用场景
  }
  const nav = (navigator.language || "zh").toLowerCase();
  return nav.startsWith("zh") ? "zh" : "en";
}

const zh = {
  app: {
    windowTitle: "AgyToolkit · AGY 工具箱",
    brandSub: "AGY 纯本地工具箱 v0.1",
    navUsage: "用量统计",
    navAccounts: "账号管理",
    navEnhancements: "增强注入",
    navStatus: "状态与自救",
    safetyTitle: "纯本地零风控原则",
    safetyDesc: "不联网查云端额度 · 不做反代 · 只启动官方原版客户端 · 凭据 DPAPI 本机加密",
    langLabel: "界面语言",
    trayWatchdogResumed: "防卡死监控已从托盘恢复",
    trayWatchdogPaused: "防卡死监控已从托盘暂停",
  },
  usage: {
    title: "本地用量统计",
    descPrefix: "以只读模式解析本地 ",
    descSuffix: "，绝不联网探测，成本按本地参考单价估算",
    rangeToday: "当天",
    range7d: "最近 7 天",
    range30d: "最近 30 天",
    rangeAll: "全部记录",
    allModels: "全部模型",
    priceTable: "单价表",
    syncing: "同步中...",
    refresh: "刷新",
    loadFailed: (err: string) => `读取本地用量库失败: ${err}`,
    pricesSaved: "模型单价已保存，正在重新计算成本",
    kpiCost: "API 成本估算",
    kpiScannedDbs: (n: number) => `扫描 ${n} 个本地会话库`,
    kpiCalls: "总请求数",
    kpiModels: (n: number) => `涉及 ${n} 个模型`,
    kpiTokens: "真实消耗 Tokens",
    kpiInOut: (inp: string, out: string) => `输入 ${inp} · 输出 ${out}`,
    kpiCacheRate: "缓存命中率",
    kpiCacheDetail: (read: string, write: string) => `缓存命中 ${read} · 写入 ${write}`,
    hourlyTitle: "Tokens · 按小时分布",
    updatedAt: (t: string) => `更新于 ${t}`,
    hourlyTooltip: (label: string, tokens: string, calls: number) =>
      `${label} · ${tokens} tokens (${calls} 次请求)`,
    logTitle: (n: number) => `请求日志（最近 ${n} 条）`,
    logHint: "历史记录暂按总账展示，不强行反推账号归属",
    colTime: "时间",
    colSource: "来源",
    colModel: "模型",
    colCost: "API 成本估算",
    colInput: "新增输入",
    colOutput: "输出",
    colCacheRead: "缓存命中",
    colSpeed: "速度",
    colTtft: "首字",
    timeUncertain: "时间无法确认",
    emptyRecords: "当前时间范围暂无本地模型调用记录",
    priceModalTitle: "模型本地参考单价（美元 / 1M Tokens）",
    cancel: "取消",
    saveAndRecalc: "保存并重算",
    priceInput: "输入",
    priceOutput: "输出",
    priceCacheRead: "缓存命中",
    priceCacheWrite: "缓存写入",
  },
  accounts: {
    title: "本地账号切换（零外网快照）",
    desc: "纯本地 Windows DPAPI 加密凭据快照；切走前自动回写当前最新 token，始终只启动官方原版客户端",
    currentLoginTitle: "从本地 Windows 凭据管理器读取的当前 Antigravity 登录邮箱",
    currentLoginPrefix: "当前登录：",
    createTitle: "新建账号档案",
    namePlaceholder: "账号名称（如：主力 Pro）",
    notePlaceholder: "备注（如：订阅邮箱提示或用途）",
    addBtn: "添加档位",
    colorLabel: "色标：",
    captureNowLabel: "同时加密捕获当前 Antigravity 已登录的凭据",
    emptyList: "尚未添加任何账号。请先在上方填写名称并勾选「同时捕获当前已登录凭据」来建立第一个档案。",
    nameRequiredAdd: "请先填写账号名称（如：主力 Pro）",
    createdWithCapture: (email: string | null) =>
      `已建档并捕获凭据${email ? `（${email}）` : ""}`,
    createdSlotOnly: "已添加账号档位（请登录该号后点击「捕获当前凭据」）",
    nameRequiredEdit: "账号名称不能为空",
    updatedAccount: (name: string) => `已更新账号「${name}」信息`,
    capturedCredential: (name: string, email: string | null) =>
      `已为「${name}」加密保存最新凭据${email ? `（${email}）` : ""}`,
    switchedAccount: (name: string) =>
      `已回写旧凭据并切换启动「${name}」（官方原版客户端）`,
    retrySet: (name: string) => `已为「${name}」设置预计重试时间提醒`,
    retryCleared: "已清除重试提醒",
    invalidTimeFormat: "时间格式无效，请输入如 18:30 或完整日期时间",
    deletedAccount: (name: string) => `已删除「${name}」及其本地加密快照`,
    editNamePlaceholder: "账号名称",
    editNotePlaceholder: "备注（可选）",
    save: "保存",
    cancel: "取消",
    activeBadge: "当前使用中",
    vaultReadyBadge: "凭据已加密就绪",
    vaultEmptyBadge: "尚未捕获凭据",
    editBtn: "编辑",
    editBtnTitle: "修改账号名称、备注与色标",
    captureBtn: "捕获当前凭据",
    captureOverwriteTitle: "该档位已有凭据，点击将弹出二次确认后再覆盖",
    captureNewTitle: "把当前系统已登录的 Antigravity 凭据加密保存到此档位",
    switchingBtn: "切换中...",
    switchBtn: "切换并启动",
    deleteBtnTitle: "删除此账号档位及本地加密快照",
    retryExpired: (timeStr: string) => `预计 ${timeStr} 已可重试`,
    retryCountdown: (timeStr: string, h: number, m: number) =>
      `预计 ${timeStr} 可重试（剩余 ${h > 0 ? `${h}h ` : ""}${m}m）`,
    retryUnset: "预计重试时间：未设置（仅本地提醒，不查云端额度）",
    clear: "清除",
    plus5hBtn: "+5h 快捷提醒",
    manualTimePlaceholder: "手填如 18:30",
    setReminderBtn: "设置提醒",
    confirmDeleteTitle: (name: string) => `确认删除账号「${name}」？`,
    confirmOverwriteTitle: (name: string) => `确认覆盖「${name}」的已有凭据？`,
    overwriteDesc:
      "该档位已经存在加密凭据快照，继续操作将用当前 Antigravity 的登录凭据直接覆盖原快照（不可撤销）。",
    slotEmailLabel: "原档位邮箱：",
    liveEmailLabel: "当前系统登录：",
    unrecorded: "未记录",
    notDetected: "未检测到",
    emailMismatchWarn:
      "注意：当前登录邮箱与原档位邮箱不一致！如果只是想保存另一个号，请取消并点击上方「添加档位」。",
    deleteDescPrefix: "删除后将同时移除本地加密凭据文件（",
    deleteDescSuffix: "），该操作不可恢复。",
    confirmOverwriteBtn: "确认覆盖原凭据",
    confirmDeleteBtn: "确认删除",
  },
  enhancements: {
    loading: "正在加载增强注入配置...",
    title: "本地增强注入（CDP 引擎）",
    descPrefix: "仅连接 ",
    descSuffix: " 调试端口，不修改安装包，不碰凭据，不发外网请求",
    applyNowBtn: "立即同步到 AGY",
    savingBtn: "保存中...",
    saveBtn: "保存并生效",
    stateOn: "已开启",
    stateOff: "已关闭",
    localizeTitle: "界面完整汉化（含设置页与侧边栏）",
    localizeDesc:
      "内置 4,500+ 条 Antigravity 官方界面词典，覆盖设置页、侧边栏、菜单与弹窗；关闭开关可无损还原英文",
    translateTitle: "思考过程自动翻译为中文",
    translateDesc:
      "按段落独立增量翻译英文思考过程，已译段落自动锁定不闪烁，保留代码标识符并支持一键切换原文",
    metricsTitle: "底部模型栏实时指标胶囊",
    metricsDesc: "在底部模型名旁显示实时生成速度、全会话缓存命中率与上下文占比",
    watchdogTitle: "防卡死自动恢复（Watchdog）",
    watchdogDesc:
      "开启后在底栏显示守护胶囊与悬浮详情，自动过滤跳秒与命令运行态，超时前弹出可取消倒计时",
    contextMenuTitle: "文件右键菜单（打开方式 / 文件管理器）",
    contextMenuDesc:
      "在聊天文件胶囊、产物卡片、Diff 与路径上右键，支持在文件管理器中定位、选择本机 IDE/终端打开、复制内容与另存为",
    trayTitle: "关闭主窗口时常驻系统托盘",
    trayDesc:
      "保持后台 CDP 守护、翻译桥接与右键打开通道可用，可在系统托盘右键彻底退出",
    proxyTitle: "免 TUN 本地代理启动（No-TUN Proxy）",
    proxyDesc:
      "由 AgyToolkit 重启或切号启动 AGY 时，为客户端与后台 Language Server 进程树注入代理环境变量与 Chromium 参数，并放行 127.0.0.1 回环，无需开启全局 TUN",
    proxyCardTitle: "免 TUN 代理启动配置",
    proxyModeAuto: "自动跟随 Windows 系统代理",
    proxyModeManual: "手动指定代理地址",
    proxyAutoDetected: (url: string) => `已检测到系统代理：${url}`,
    proxyAutoDisabled: "当前 Windows 未开启系统代理（请先开启 Clash / v2rayN 系统代理或改用手动指定）",
    proxyUrlPlaceholder: "如 http://127.0.0.1:7897 或 socks5://127.0.0.1:10808",
    proxyDisableQuicLabel: "启动时附加 --disable-quic（防止 UDP/QUIC 绕过本地 HTTP 代理，推荐）",
    proxyTestBtn: "检测代理端口",
    proxyTestingBtn: "检测中...",
    proxyApplyRestartBtn: "保存并重启 AGY 生效",
    proxyRestartingBtn: "重启中...",
    proxyStatusOk: (url: string, ms: number) => `本地端口可达 · ${url} (${ms}ms)`,
    proxyStatusUnreachable: (hp: string) => `端口不可达 · ${hp}（请确认代理客户端已启动）`,
    proxyStatusSystemDisabled: "Windows 系统代理未启用",
    proxyStatusEmptyManual: "请先填写手动代理地址",
    proxyStatusInvalid: "代理地址格式无效（示例：http://127.0.0.1:7897）",
    proxyHint: "提示：环境变量仅在启动新进程时生效；切号或点击「保存并重启 AGY 生效」将自动应用",
    proxyRestartedWithProxy: (url: string) => `已保存并重启 AGY（免 TUN 代理：${url}）`,
    proxyRestartedDirect: "已保存并安全重启 AGY（直连模式）",
    openAppsTitle: "右键「打开方式」可用程序（自动探测 + 自定义）",
    redetectBtn: "重新探测",
    removeBtn: "移除",
    appNamePlaceholder: "显示名称（如 Typora）",
    appPathPlaceholder: "可执行文件路径（如 C:\\Program Files\\...\\app.exe）",
    appArgsPlaceholder: "参数模板（可选，默认 {path}）",
    addAppBtn: "添加程序",
    missingAppFields: "请填写程序名称与可执行文件路径",
    watchdogParamsTitle: "防卡死 Watchdog 策略参数",
    idleSecLabel: "静默超时判定（秒）",
    countdownSecLabel: "触发前可取消倒计时（秒）",
    countdownSecHint: "支持自定义 1 ~ 60 秒（默认 5 秒）",
    maxRetriesLabel: "单任务累计熔断上限（次）",
    maxRetriesHint: "支持自定义 1 ~ 20 次（默认 2 次）",
    savedPendingAgy: "配置已保存（待 Antigravity 启动后自动生效）",
    savedAndSynced: "增强配置已保存并同步到 Antigravity",
    syncedNow: "增强配置已立即同步到 Antigravity",
  },
  status: {
    title: "运行状态与自救诊断",
    desc: "快速检查 AGY 客户端、本地 CDP 调试通道与用量数据库状态",
    refreshBtn: "刷新诊断",
    restartingBtn: "重启中...",
    restartBtn: "安全重启当前 AGY 实例",
    restartSuccess: "已安全重启当前 Antigravity 实例",
    clientTitle: "官方 Antigravity 客户端",
    clientNotFound: "未检测到安装路径",
    detectingClient: "正在检测本地客户端...",
    versionPrefix: "版本 ",
    detecting: "检测中…",
    runningPids: (n: number) => `运行中（${n} 个进程）`,
    notRunning: "未启动",
    cdpTitle: "本地 CDP 调试通道",
    cdpDesc:
      "供全界面汉化、思考过程翻译、文件右键菜单、底栏实时指标与防卡死 Watchdog 使用",
    cdpConnected: (port: number | null) => `已连接（127.0.0.1:${port ?? "?"}）`,
    cdpDisconnected: "未连接（请以 --remote-debugging-port=0 启动 AGY）",
    dbUpdatedTitle: "本地用量数据库最后更新时间",
    noRecord: "暂无记录",
    lastWatchdogTitle: "最近一次防卡死事件",
    lastWatchdogDesc: "触发自动停止重试或侧栏卡顿提醒时记录原因",
    noWatchdogEvent: "尚无触发记录",
    monitorTitle: (n: number) => `后台全会话防卡死监控（${n} 条运行中）`,
    monitorDesc:
      "按会话 ID 与当前轮次独立计时，切换页面不清空计时；侧栏会话超时会点名提醒，恢复前强校验操作目标",
    stalledBadge: (n: number) => `侧栏 ${n} 条疑似卡住`,
    monitorNormalBadge: "后台监控正常",
    noRunningSessions: "当前没有检测到正在运行的 AGY 会话",
    foregroundBadge: "当前前台",
    backgroundBadge: "侧栏后台",
    sessionMeta: (turnIdx: number, stepIdx: number, kb: number) =>
      `轮次起点 #${turnIdx} · 最新步骤 #${stepIdx} · 本轮数据 ${kb} KB`,
    toolRunningBadge: "命令执行中",
    stalledSecBadge: (idle: number, th: number) => `疑似卡住 ${idle}s / ${th}s`,
    idleSecBadge: (idle: number, th: number) => `静默 ${idle}s / ${th}s`,
  },
};

export type Messages = typeof zh;

const en: Messages = {
  app: {
    windowTitle: "AgyToolkit · Antigravity Companion",
    brandSub: "Local-First AGY Toolkit v0.1",
    navUsage: "Usage Stats",
    navAccounts: "Accounts",
    navEnhancements: "Enhancements",
    navStatus: "Status & Recovery",
    safetyTitle: "Local-First Zero-Risk",
    safetyDesc:
      "No cloud quota probing · No API proxy · Official client only · DPAPI local vault",
    langLabel: "Language",
    trayWatchdogResumed: "Watchdog resumed from system tray",
    trayWatchdogPaused: "Watchdog paused from system tray",
  },
  usage: {
    title: "Local Usage Statistics",
    descPrefix: "Parses local ",
    descSuffix:
      " in read-only mode without network probing; costs are estimated from local reference prices",
    rangeToday: "Today",
    range7d: "Last 7 Days",
    range30d: "Last 30 Days",
    rangeAll: "All Time",
    allModels: "All Models",
    priceTable: "Pricing",
    syncing: "Syncing...",
    refresh: "Refresh",
    loadFailed: (err: string) => `Failed to read local usage database: ${err}`,
    pricesSaved: "Model prices saved. Recalculating costs...",
    kpiCost: "Est. API Cost",
    kpiScannedDbs: (n: number) => `Scanned ${n} local conversation DBs`,
    kpiCalls: "Total Requests",
    kpiModels: (n: number) => `Across ${n} models`,
    kpiTokens: "Total Tokens",
    kpiInOut: (inp: string, out: string) => `In ${inp} · Out ${out}`,
    kpiCacheRate: "Cache Hit Rate",
    kpiCacheDetail: (read: string, write: string) => `Hit ${read} · Write ${write}`,
    hourlyTitle: "Tokens · Hourly Distribution",
    updatedAt: (t: string) => `Updated ${t}`,
    hourlyTooltip: (label: string, tokens: string, calls: number) =>
      `${label} · ${tokens} tokens (${calls} requests)`,
    logTitle: (n: number) => `Request Logs (Latest ${n})`,
    logHint: "Historical usage is aggregated locally without guessing account attribution",
    colTime: "Time",
    colSource: "Workspace",
    colModel: "Model",
    colCost: "Est. API Cost",
    colInput: "New Input",
    colOutput: "Output",
    colCacheRead: "Cache Hit",
    colSpeed: "Speed",
    colTtft: "TTFT",
    timeUncertain: "Time unconfirmed",
    emptyRecords: "No local model requests found in the selected time range",
    priceModalTitle: "Local Reference Model Pricing (USD / 1M Tokens)",
    cancel: "Cancel",
    saveAndRecalc: "Save & Recalculate",
    priceInput: "Input",
    priceOutput: "Output",
    priceCacheRead: "Cache Hit",
    priceCacheWrite: "Cache Write",
  },
  accounts: {
    title: "Local Account Switcher (Offline Vault)",
    desc: "Local Windows DPAPI encrypted credential snapshots; writes back the latest token before switching and always launches the official client",
    currentLoginTitle:
      "Current Antigravity sign-in email read from Windows Credential Manager",
    currentLoginPrefix: "Signed in: ",
    createTitle: "New Account Profile",
    namePlaceholder: "Account name (e.g. Main Pro)",
    notePlaceholder: "Note (e.g. email hint or purpose)",
    addBtn: "Add Profile",
    colorLabel: "Tag Color:",
    captureNowLabel: "Capture & encrypt currently signed-in Antigravity credentials",
    emptyList:
      'No account profiles yet. Enter a name above and keep "Capture currently signed-in credentials" checked to create your first profile.',
    nameRequiredAdd: "Please enter an account name (e.g. Main Pro)",
    createdWithCapture: (email: string | null) =>
      `Profile created & credentials captured${email ? ` (${email})` : ""}`,
    createdSlotOnly:
      'Profile slot added (sign in with that account and click "Capture Credentials")',
    nameRequiredEdit: "Account name cannot be empty",
    updatedAccount: (name: string) => `Updated account "${name}"`,
    capturedCredential: (name: string, email: string | null) =>
      `Encrypted and saved latest credentials for "${name}"${email ? ` (${email})` : ""}`,
    switchedAccount: (name: string) =>
      `Saved previous credentials and launched "${name}" (official client)`,
    retrySet: (name: string) => `Set local retry reminder for "${name}"`,
    retryCleared: "Retry reminder cleared",
    invalidTimeFormat: "Invalid time format. Enter e.g. 18:30 or a full date/time",
    deletedAccount: (name: string) => `Deleted "${name}" and its local encrypted vault`,
    editNamePlaceholder: "Account name",
    editNotePlaceholder: "Note (optional)",
    save: "Save",
    cancel: "Cancel",
    activeBadge: "Active",
    vaultReadyBadge: "Vault Ready",
    vaultEmptyBadge: "Not Captured",
    editBtn: "Edit",
    editBtnTitle: "Edit account name, note, and color tag",
    captureBtn: "Capture Credentials",
    captureOverwriteTitle:
      "This profile already has a vault; clicking will ask for confirmation before overwriting",
    captureNewTitle:
      "Encrypt and save the currently signed-in Antigravity credentials to this profile",
    switchingBtn: "Switching...",
    switchBtn: "Switch & Launch",
    deleteBtnTitle: "Delete this account profile and its local encrypted snapshot",
    retryExpired: (timeStr: string) => `Ready to retry since ${timeStr}`,
    retryCountdown: (timeStr: string, h: number, m: number) =>
      `Retry around ${timeStr} (${h > 0 ? `${h}h ` : ""}${m}m left)`,
    retryUnset: "Retry reminder: Not set (local timer only, no cloud probing)",
    clear: "Clear",
    plus5hBtn: "+5h Quick Reminder",
    manualTimePlaceholder: "e.g. 18:30",
    setReminderBtn: "Set Reminder",
    confirmDeleteTitle: (name: string) => `Delete account "${name}"?`,
    confirmOverwriteTitle: (name: string) => `Overwrite existing vault for "${name}"?`,
    overwriteDesc:
      "This profile already contains an encrypted credential snapshot. Continuing will overwrite it with the currently signed-in Antigravity credentials (irreversible).",
    slotEmailLabel: "Profile Email: ",
    liveEmailLabel: "Current Sign-in: ",
    unrecorded: "Not recorded",
    notDetected: "Not detected",
    emailMismatchWarn:
      'Warning: The currently signed-in email differs from this profile! To save another account, cancel and use "Add Profile" above.',
    deleteDescPrefix:
      "Deleting this profile will also remove its local encrypted vault file (",
    deleteDescSuffix: "). This action cannot be undone.",
    confirmOverwriteBtn: "Confirm Overwrite",
    confirmDeleteBtn: "Confirm Delete",
  },
  enhancements: {
    loading: "Loading enhancement settings...",
    title: "Local Enhancement Injection (CDP Engine)",
    descPrefix: "Connects only to local ",
    descSuffix:
      " debug port; never patches binaries, never touches credentials, and stays local",
    applyNowBtn: "Sync to AGY Now",
    savingBtn: "Saving...",
    saveBtn: "Save & Apply",
    stateOn: "Enabled",
    stateOff: "Disabled",
    localizeTitle: "Full Chinese UI Localization (Settings & Sidebar)",
    localizeDesc:
      "Built-in 4,500+ Antigravity UI dictionary covering settings, sidebar, menus, and dialogs; toggle off to restore English losslessly",
    translateTitle: "Auto-Translate Thinking Process to Chinese",
    translateDesc:
      "Incrementally translates English thinking paragraphs without flicker, preserves inline code identifiers, and supports toggling original text",
    metricsTitle: "Bottom Bar Live Metrics Capsule",
    metricsDesc:
      "Displays live generation speed (TPS), session cache hit rate, and context usage next to the model selector",
    watchdogTitle: "Auto-Recovery Watchdog",
    watchdogDesc:
      "Shows a guardian capsule in the bottom bar, ignores active command runs, and displays a cancellable countdown before recovery",
    contextMenuTitle: "File Context Menu (Open With / File Explorer)",
    contextMenuDesc:
      "Right-click file pills, artifact cards, diffs, and paths to reveal in Explorer, open in detected IDEs/terminals, copy contents, or Save As",
    trayTitle: "Minimize to System Tray on Close",
    trayDesc:
      "Keeps background CDP sync, translation bridge, and file actions alive; right-click the tray icon to exit completely",
    proxyTitle: "No-TUN Local Proxy Launcher",
    proxyDesc:
      "When AgyToolkit launches or switches accounts, injects proxy env vars & Chromium flags into the entire AGY + Language Server process tree while bypassing 127.0.0.1 loopback",
    proxyCardTitle: "No-TUN Proxy Launch Configuration",
    proxyModeAuto: "Auto-follow Windows System Proxy",
    proxyModeManual: "Manual Proxy URL",
    proxyAutoDetected: (url: string) => `Detected system proxy: ${url}`,
    proxyAutoDisabled:
      "Windows system proxy is currently off (enable your proxy app's system proxy or switch to Manual)",
    proxyUrlPlaceholder: "e.g. http://127.0.0.1:7897 or socks5://127.0.0.1:10808",
    proxyDisableQuicLabel:
      "Pass --disable-quic on launch (prevents UDP/QUIC from bypassing local HTTP proxies, recommended)",
    proxyTestBtn: "Test Proxy Port",
    proxyTestingBtn: "Testing...",
    proxyApplyRestartBtn: "Save & Restart AGY",
    proxyRestartingBtn: "Restarting...",
    proxyStatusOk: (url: string, ms: number) => `Port reachable · ${url} (${ms}ms)`,
    proxyStatusUnreachable: (hp: string) =>
      `Port unreachable · ${hp} (make sure your local proxy app is running)`,
    proxyStatusSystemDisabled: "Windows system proxy is disabled",
    proxyStatusEmptyManual: "Enter a manual proxy URL first",
    proxyStatusInvalid: "Invalid proxy URL format (e.g. http://127.0.0.1:7897)",
    proxyHint:
      'Note: Environment variables apply when launching AGY. Use "Save & Restart AGY" or Switch Account to activate.',
    proxyRestartedWithProxy: (url: string) =>
      `Saved & restarted AGY (No-TUN proxy: ${url})`,
    proxyRestartedDirect: "Saved & safely restarted AGY (direct mode)",
    openAppsTitle: 'Context Menu "Open With" Apps (Auto-Detected + Custom)',
    redetectBtn: "Re-detect",
    removeBtn: "Remove",
    appNamePlaceholder: "Display name (e.g. Typora)",
    appPathPlaceholder: "Executable path (e.g. C:\\Program Files\\...\\app.exe)",
    appArgsPlaceholder: "Args template (optional, default {path})",
    addAppBtn: "Add App",
    missingAppFields: "Please enter both app display name and executable path",
    watchdogParamsTitle: "Watchdog Recovery Parameters",
    idleSecLabel: "Idle Timeout Threshold (sec)",
    countdownSecLabel: "Cancellable Countdown (sec)",
    countdownSecHint: "Custom range: 1 ~ 60 sec (default 5s)",
    maxRetriesLabel: "Max Retries per Task",
    maxRetriesHint: "Custom range: 1 ~ 20 times (default 2)",
    savedPendingAgy: "Settings saved (will apply automatically once Antigravity starts)",
    savedAndSynced: "Enhancement settings saved and synced to Antigravity",
    syncedNow: "Enhancements synced to Antigravity",
  },
  status: {
    title: "System Status & Recovery Diagnostics",
    desc: "Quickly inspect the Antigravity client, local CDP debug channel, and usage database status",
    refreshBtn: "Refresh",
    restartingBtn: "Restarting...",
    restartBtn: "Safely Restart AGY Instance",
    restartSuccess: "Safely restarted the current Antigravity instance",
    clientTitle: "Official Antigravity Client",
    clientNotFound: "Installation path not detected",
    detectingClient: "Detecting local client...",
    versionPrefix: "Version ",
    detecting: "Checking…",
    runningPids: (n: number) => `Running (${n} processes)`,
    notRunning: "Not Running",
    cdpTitle: "Local CDP Debug Channel",
    cdpDesc:
      "Powers UI localization, thinking translation, file context menu, live metrics capsule, and Watchdog",
    cdpConnected: (port: number | null) => `Connected (127.0.0.1:${port ?? "?"})`,
    cdpDisconnected: "Disconnected (launch AGY with --remote-debugging-port=0)",
    dbUpdatedTitle: "Local Usage DB Last Updated",
    noRecord: "No records yet",
    lastWatchdogTitle: "Latest Watchdog Event",
    lastWatchdogDesc: "Records auto-recovery triggers or background stall alerts",
    noWatchdogEvent: "No events recorded",
    monitorTitle: (n: number) => `Background Multi-Session Watchdog (${n} running)`,
    monitorDesc:
      "Tracks each session ID & turn independently across page switches; alerts on background stalls and verifies targets before recovery",
    stalledBadge: (n: number) => `${n} background stalled`,
    monitorNormalBadge: "Monitoring Normal",
    noRunningSessions: "No active Antigravity sessions detected",
    foregroundBadge: "Foreground",
    backgroundBadge: "Background",
    sessionMeta: (turnIdx: number, stepIdx: number, kb: number) =>
      `Turn #${turnIdx} · Step #${stepIdx} · Payload ${kb} KB`,
    toolRunningBadge: "Running Command",
    stalledSecBadge: (idle: number, th: number) => `Stalled ${idle}s / ${th}s`,
    idleSecBadge: (idle: number, th: number) => `Idle ${idle}s / ${th}s`,
  },
};

const BUILTIN_APP_EN_NAMES: Record<string, string> = {
  默认应用: "Default App",
  文件资源管理器: "File Explorer",
  记事本: "Notepad",
  "选择其他应用...": "Choose Another App...",
  "选择其他应用…": "Choose Another App...",
};

export function localizeDetectedAppName(name: string, locale: Locale): string {
  if (locale === "zh") return name;
  return BUILTIN_APP_EN_NAMES[name] ?? name;
}

export function localizeBackendSyncMsg(raw: string, locale: Locale): string {
  if (locale === "zh") return raw;
  if (raw.includes("待 Antigravity 启动后")) {
    return en.enhancements.savedPendingAgy;
  }
  if (raw.includes("已注入") || raw.includes("已同步")) {
    return en.enhancements.syncedNow;
  }
  return raw;
}

interface I18nContextValue {
  locale: Locale;
  setLocale: (next: Locale) => void;
  t: Messages;
}

const I18nContext = createContext<I18nContextValue>({
  locale: "zh",
  setLocale: () => {},
  t: zh,
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(detectInitialLocale);

  const setLocale = (next: Locale) => {
    setLocaleState(next);
    try {
      window.localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // 忽略存储写入异常
    }
  };

  const t = locale === "en" ? en : zh;

  useEffect(() => {
    document.documentElement.lang = locale === "en" ? "en" : "zh-CN";
    document.title = t.app.windowTitle;
  }, [locale, t.app.windowTitle]);

  return (
    <I18nContext.Provider value={{ locale, setLocale, t }}>
      {children}
    </I18nContext.Provider>
  );
}

export function useI18n() {
  return useContext(I18nContext);
}
