import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import type { UsageSourceFilter } from "./types";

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
    brandSub: "AGY 纯本地工具箱",
    navUsage: "用量统计",
    navAccounts: "账号管理",
    navEnhancements: "增强注入",
    navCodexReview: "Codex 协同",
    navStatus: "状态与自救",
    safetyTitle: "纯本地零风控原则",
    safetyDesc: "不联网查云端额度 · 不做反代 · 只启动官方原版客户端 · 凭据 DPAPI 本机加密",
    langLabel: "界面语言",
    trayWatchdogResumed: "防卡死监控已从托盘恢复",
    trayWatchdogPaused: "防卡死监控已从托盘暂停",
  },
  codexReview: {
    title: "Codex 协同",
    environment: "运行环境",
    installed: "插件已安装",
    missing: "插件未安装",
    check: "运行体检",
    checking: "体检中…",
    checkHint: "体检会启动已安装的插件和 Codex，读取账号与可用模型信息。",
    unchecked: "尚未体检",
    ready: "Codex 已就绪",
    notReady: "Codex 未就绪",
    binary: "Codex 路径",
    version: "版本",
    source: "来源",
    handshake: "握手耗时",
    model: "模型",
    foundHistory: "插件历史条数",
    details: "诊断详情",
    settings: "默认协同偏好",
    advanced: "高级设置",
    provider: "模型来源",
    inherited: "本机 Codex",
    customApi: "自定义 API",
    invalidApi: "自定义 API 地址无效",
    clearInvalidApi: "清除无效 API 并使用本机 Codex",
    discover: "获取模型",
    discovering: "获取中…",
    refreshModels: "刷新模型",
    key: "API Key",
    savedKey: "留空沿用已保存的 Key",
    searchModels: "筛选模型",
    noModels: "没有匹配的模型，可手动填写模型 ID。",
    activeModel: "当前默认模型",
    pending: "有未保存的修改",
    chooseModel: "模型 ID",
    apiHint: "使用兼容 Responses API 的地址，包含版本前缀（如 /v1）。",
    preferences: "模型与推理",
    dispatchHint: "在 AGY 对话里说「让 Codex 审核当前方案」「让 Codex 审核当前修改」或「让 Codex 执行方案」。",
    sandboxWorkspace: "工作区沙箱",
    sandboxFullAccess: "无沙箱完全访问",
    sandboxSafeHint: "写入仅限目标工作区，网络访问默认禁用，可在下方启用。沙箱模式下遇到 vite/vitest 调试任务可交由 AGY 执行，常规打包留给 AGY 审核阶段运行。",
    sandboxDangerHint: "高风险：Codex 执行期间拥有与本机终端同等的文件读写权限，仅建议在完全信任的自有项目中按需开启。",
    sandboxNetworkDisabled: "禁用（默认断网）",
    sandboxNetworkEnabled: "启用（工作区沙箱内允许联网）",
    sandboxNetworkOfflineHint: "默认禁用网络访问，降低沙箱内命令外连风险。",
    sandboxNetworkEnabledHint: "放开工作区沙箱内的网络访问（如拉取依赖或访问远程接口），文件写入仍限制在目标工作区内。",
    sandboxNetworkFullAccessHint: "当前已选择无沙箱完全访问模式，默认允许联网；切回工作区沙箱后将按此处设置生效。",
    reuseThreadEnabled: "启用（默认，同对话分轨复用热线程）",
    reuseThreadDisabled: "禁用（每次任务新建独立线程）",
    reuseThreadEnabledHint: "同一 AGY 对话内，连续执行共用执行线程、连续审核共用只读审核线程，可将 Codex 缓存命中率保持在 90%+。",
    reuseThreadDisabledHint: "每次调用 Codex 都强制开启全新线程，彻底隔离上下文，但每次需重新冷启动缓存。",
    ephemeralDisabled: "禁用（默认，允许写入 Codex 会话日志）",
    ephemeralEnabled: "启用（临时会话，不写入 Codex Desktop 列表）",
    ephemeralDisabledHint: "桥接会话会同步落盘到 ~/.codex/sessions，支持跨进程续接热线程，且 CC Switch 与 Codex Desktop 均可查看。",
    ephemeralEnabledHint: "不写入 ~/.codex/sessions，保持 Codex Desktop 列表清爽；AgyToolkit 仍会通过桥接账本完整记录 Codex 消耗。",
    ephemeralReuseConflictHint: "提示：当前同时开启了「临时会话」与「同对话复用」——跨进程执行的任务因未落盘无法续接原线程，仅同连接内的审核可内存复用；如需执行复用请关闭临时会话。",
    usageLine: (total: string, hitRate: string, calls: number) =>
      `消耗 ${total} tokens · 缓存命中 ${hitRate}% · ${calls} 次调用`,
    save: "保存修改",
    saved: "协同偏好已保存",
    reload: "重新读取",
    reloadDiscard: "重新读取并放弃修改",
    reset: "备份并重置…",
    resetPrompt: "将保留原文件的备份，并恢复插件默认值。",
    confirmReset: "确认备份并重置",
    cancel: "取消",
    backup: "备份文件",
    loading: "读取中…",
    defaults: "跟随默认",
    enabled: "启用",
    disabled: "禁用",
    fields: {
      executionSandbox: "Codex 执行沙箱",
      executionNetworkAccess: "工作区沙箱联网",
      reuseThread: "同对话复用 Codex 线程",
      ephemeralThreads: "桥接临时会话（Ephemeral）",
      defaultModel: "默认模型",
      defaultPlanEffort: "方案审核推理档位",
      apiBaseUrl: "API Base URL",
      defaultExecutionEffort: "执行思考强度",
      defaultDiffEffort: "代码审核推理档位",
      defaultDiffMode: "代码审核模式",
      waitSeconds: "审核等待时间（秒）",
      maxHistoryEntries: "历史保留条数",
      enableHistoryLog: "记录协同历史",
      allowProjectPolicyOverrides: "允许项目配置覆盖审核策略",
      customInstructions: "补充审核指令",
      ignorePaths: "审核忽略路径（每行一条）",
    },
    mode: { structured: "结构化", adversarial: "对抗审查", native: "原生审核" },
    unsupported: "当前模型未列出这个档位。修改档位前会保留原值。",
    history: "协同历史",
    refresh: "刷新历史",
    allProjects: "全部项目",
    allResults: "全部结果",
    historyCount: (shown: number, matches: number, total: number) =>
      "显示 " + shown + " 条 · 匹配 " + matches + " 条 · 项目范围内共 " + total + " 条",
    invalidLines: (count: number) => "已跳过 " + count + " 条无效历史记录。",
    truncated: "统计与筛选覆盖文件末尾最近 32 MiB。",
    projectsTruncated: "项目筛选最多列出 200 个项目。",
    noHistory: "没有匹配的协同记录。",
    columns: { time: "时间", result: "结果", project: "项目", review: "任务内容", duration: "耗时" },
    kind: { plan: "方案", diff: "代码", followup: "复核", execution: "执行" },
    category: { RUNNING: "运行中", APPROVE: "通过", WARN: "提醒", BLOCK: "发现问题", FAILED: "失败", CANCELLED: "已取消", EXECUTED: "执行完成", OTHER: "其他" },
    errors: {
      unknown: "操作失败。",
      homeUnavailable: "找不到用户主目录。",
      statePath: "无法解析协同配置目录。",
      pluginManifest: "无法读取插件版本。",
      pluginMissing: "找不到已安装插件的入口脚本。",
      configRead: "无法读取配置文件。",
      configTooLarge: "配置文件超过 4 MiB。",
      configRoot: "配置文件的顶层必须是 JSON 对象。",
      configJson: "配置文件包含无效的 JSON。",
      invalidSetting: "配置项的值无效。",
      configWrite: "无法写入配置文件。",
      configLock: "无法锁定配置文件。",
      configBusy: "另一个工具箱实例正在保存配置，请重试。",
      configConflict: "配置文件已被修改，请重新读取后再保存。",
      configResetUnavailable: "当前配置文件不需要重置，请重新读取。",
      configBackup: "无法备份原配置文件。",
      historyRead: "无法读取协同历史。",
      workerFailed: "后台操作意外结束。",
      apiUrl: "请输入 HTTPS 的 API 根地址，本机服务也可使用 HTTP。",
      apiKey: "请输入此地址的 API Key，或重新保存凭据。",
      apiFetch: "模型请求失败，请检查地址、凭据和网络。",
      apiCatalog: "接口未返回有效的模型列表。",
      healthPlatform: "此平台暂不支持运行体检。",
      nodeMissing: "在 PATH 中找不到 node.exe。",
      healthIo: "体检进程的输入或输出读取失败。",
      healthTimeout: "体检超过 50 秒，进程已停止。",
      healthStart: "无法启动体检进程。",
      healthPlugin: "插件报告体检失败。",
      healthResponse: "体检进程没有返回完整结果。",
      healthExit: "体检进程异常退出。",
    },
  },
  usage: {
    title: "本地用量统计",
    descPrefix: "以只读模式解析本地 ",
    descSources: (source: UsageSourceFilter): string => {
      switch (source) {
        case "agy":
          return "AGY 会话库";
        case "codex":
          return "Codex 会话/协同日志";
        case "codex_session":
          return "Codex 会话日志";
        case "codex_bridge":
          return "Codex 协同日志";
        default:
          return "AGY 会话库 + Codex 会话/协同日志";
      }
    },
    descSuffix: "，绝不联网探测，成本按本地参考单价估算",
    rangeToday: "当天",
    range24h: "最近 24 小时",
    range7d: "最近 7 天",
    range30d: "最近 30 天",
    rangeAll: "全部记录",
    sourceAll: "全部来源",
    sourceAgy: "Antigravity",
    sourceCodex: "Codex 全部",
    sourceCodexSession: "Codex 会话",
    sourceCodexBridge: "Codex 协同",
    badgeAgy: "AGY 会话",
    badgeCodexSession: "Codex 会话",
    badgeCodexBridge: "Codex 协同",
    allModels: "全部模型",
    priceTable: "单价表",
    autoRefresh: "自动刷新",
    autoRefreshTitle: "开启后仅在当前页面可见时按设定间隔静默刷新本地用量数据",
    intervalSec: (sec: number) => `${sec}秒`,
    syncing: "同步中...",
    refresh: "刷新",
    loadFailed: (err: string) => `读取本地用量库失败: ${err}`,
    pricesSaved: "模型单价已保存，正在重新计算成本",
    kpiCost: "API 成本估算",
    kpiScannedDbs: (n: number) => `扫描 ${n} 个本地会话库`,
    kpiScannedSources: (
      source: UsageSourceFilter,
      agy: number,
      codex: number,
      bridge: number
    ): string => {
      switch (source) {
        case "agy":
          return `AGY ${agy} 库`;
        case "codex":
          return `Codex ${codex} 会话 · 协同 ${bridge} 条`;
        case "codex_session":
          return `Codex ${codex} 会话`;
        case "codex_bridge":
          return `Codex 协同 ${bridge} 条`;
        default:
          return `AGY ${agy} 库 · Codex ${codex} 会话 · 协同 ${bridge} 条`;
      }
    },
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
    colCacheRate: "缓存命中率",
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
    tabAgy: "Antigravity 账号",
    tabCodex: "Codex 账号",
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
  codexAccounts: {
    title: "Codex 轻量切号（保留对话）",
    desc: "DPAPI 加密管理官方 OAuth 与 API 中转站；切走前自动回写最新 token，统一 model_provider 与历史会话可见性，无损局部改写 config.toml",
    liveOfficial: (email: string | null, plan: string | null) =>
      `官方 OAuth${email ? ` · ${email}` : ""}${plan ? ` (${plan.toUpperCase()})` : ""}`,
    liveApi: (url: string | null, model: string | null) =>
      `API 中转${url ? ` · ${url}` : ""}${model ? ` · ${model}` : ""}`,
    liveNone: "未检测到 ~/.codex/auth.json",
    unifySwitchLabel: "切号时自动统一历史会话可见性",
    unifySwitchHint: "默认开启：统一 state_5.sqlite 的 model_provider 并解除账号隔离，切换后保留全部历史对话（首次自动备份）",
    autoRestartLabel: "切号后自动重启 Codex",
    autoRestartHint: "默认开启：切号前优雅关闭旧 Codex Desktop 防覆盖/锁库，切完自动拉起官方 Codex 立即生效",
    unifyNowBtn: "立即统一历史会话",
    addAccountBtn: "添加账号",
    addModalTitle: "添加 Codex 账号",
    settingsBtn: "切号设置",
    filterAll: "全部",
    filterOauth: "官方 OAuth",
    filterApi: "API 中转",
    activeCurrentBtn: "当前使用",
    unifyDone: (threads: number, sessions: number) =>
      threads > 0
        ? `已统一 ${threads} 条历史会话（同步 ${sessions} 个会话元数据），切号后全部可见`
        : "全部历史会话均已统一，无需变更",
    importCcBtn: "从 cc-switch 导入",
    importingCcBtn: "导入中...",
    importCcDone: (oauth: number, updatedOauth: number, api: number, skipped: number): string => {
      const parts: string[] = [];
      if (oauth > 0 || api > 0) parts.push(`新增 ${oauth} 个官方账号、${api} 个中转站`);
      if (updatedOauth > 0) parts.push(`刷新 ${updatedOauth} 个官方账号最新凭据`);
      if (parts.length === 0) parts.push("所有账号已是最新");
      if (skipped > 0) parts.push(`跳过 ${skipped} 个未变更项`);
      return `从 cc-switch 导入完成：${parts.join("，")}`;
    },
    restartCodexBtn: "重启 Codex",
    restartingCodexBtn: "重启中...",
    checkQuotaBtn: "查额度",
    checkingQuotaBtn: "查询中...",
    checkAllQuotasBtn: "查全部额度",
    checkingAllQuotasBtn: "查询中...",
    quotaPrimaryLabel: "5h 额度",
    quotaSecondaryLabel: "7d 周额度",
    quotaRemaining: (pct: number): string => `剩余 ${pct}%`,
    quotaLimitReached: "已触顶",
    quotaCreditsUnlimited: "Credits 无限",
    quotaCreditsBalance: (bal: string): string => `Credits ${bal}`,
    quotaResetDone: "窗口已重置（可刷新）",
    quotaResetIn: (dur: string, at: string): string => `${dur}后重置 (${at})`,
    quotaUpdatedAt: (time: string): string => `更新于 ${time}`,
    quotaSingleOk: (name: string): string => `已刷新「${name}」官方额度`,
    quotaBatchDone: (ok: number, fail: number): string =>
      fail > 0
        ? `额度查询完成：成功 ${ok} 个，失败 ${fail} 个`
        : `已刷新全部 ${ok} 个官方账号额度`,
    warmupBtnTitle: "唤醒 5h 计时（不切号、不落盘聊天记录，向该号发一条极简消息以锁定 5h 重置窗口）",
    warmingUpTitle: "正在隔离唤醒该账号的 5h 计时…",
    warmupDoneMsg: (name: string): string =>
      `已唤醒「${name}」5h 额度计时并刷新最新额度（未切换当前主账号）`,
    quotaUnstartedHint: "（未发消息前尚未锁定计时）",
    codexRunningBadge: "Codex 运行中",
    codexStoppedBadge: "Codex 未运行",
    addOauthTab: "官方 OAuth 账号",
    addApiTab: "API 中转站",
    oauthNamePlaceholder: "名称（留空自动用邮箱前缀）",
    oauthNotePlaceholder: "备注（可选，如：主力 Plus / 备用 Pro）",
    captureCurrentBtn: "捕获当前已登录账号",
    officialLoginBtn: "官方授权登录新增",
    loggingInBtn: "等待浏览器登录...",
    officialLoginHint: "将先自动备份当前账号，再调用官方 codex.exe login 打开浏览器完成登录并加密入库",
    apiNamePlaceholder: "中转站名称（如：自建 GPT）",
    apiUrlPlaceholder: "Base URL（如：https://api.example.com/v1）",
    apiKeyPlaceholder: "API Key（DPAPI 加密保存，不落明文）",
    apiKeyEditPlaceholder: "留空则保留原加密 API Key",
    apiModelPlaceholder: "默认模型（可选，如：gpt-6.3-astra）",
    apiEffortPlaceholder: "推理强度（可选）",
    apiNotePlaceholder: "备注（可选）",
    requiresAuthLabel: "requires_openai_auth = true",
    disableStorageLabel: "disable_response_storage = true（部分自建中转需要）",
    addApiBtn: "保存 API 档位",
    emptyList: "尚未添加 Codex 账号。可点击上方「从 cc-switch 导入」、「捕获当前已登录账号」或添加 API 中转站。",
    kindOauthBadge: "官方 OAuth",
    kindApiBadge: "API 中转",
    activeBadge: "当前使用中",
    vaultReadyBadge: "已加密就绪",
    vaultEmptyBadge: "缺少凭据",
    switchBtn: "一键切换",
    switchAndRestartBtn: "切换并重启",
    switchingBtn: "切换中...",
    recaptureBtn: "更新快照",
    recaptureTitle: "用当前 ~/.codex/auth.json 更新此官方账号的加密快照",
    editBtn: "编辑",
    saveBtn: "保存",
    cancelBtn: "取消",
    deleteBtnTitle: "删除此 Codex 档位及本地加密凭据",
    confirmDeleteTitle: (name: string) => `确认删除 Codex 账号「${name}」？`,
    confirmDeleteDesc: (name: string) =>
      `删除后将移除「${name}」的本地 DPAPI 加密凭据文件，不会影响 ~/.codex 历史对话。`,
    confirmDeleteBtn: "确认删除",
    switchedMsg: (
      name: string,
      wb: string | null,
      threads: number,
      running: boolean,
      restarted: boolean,
      restartMsg: string | null
    ): string => {
      const parts = [`已切换至「${name}」`];
      if (wb) parts.push(`已回写旧号「${wb}」最新 token`);
      if (threads > 0) parts.push(`统一 ${threads} 条历史会话`);
      if (restarted) {
        parts.push("已自动重启 Codex Desktop");
      } else if (restartMsg) {
        parts.push(restartMsg);
      } else if (running) {
        parts.push("若 Codex Desktop 已打开，点右上角「重启 Codex」即可立即加载新号");
      }
      return parts.join("；");
    },
    autoRestartSettingSaved: (on: boolean): string =>
      on ? "已开启：切号后自动重启 Codex Desktop" : "已关闭切号后自动重启 Codex Desktop",
    capturedMsg: (name: string, email: string | null) =>
      `已加密保存 Codex 账号「${name}」${email ? `（${email}）` : ""}`,
    loggedInMsg: (name: string, email: string | null) =>
      `官方授权登录成功，已入库「${name}」${email ? `（${email}）` : ""}`,
    savedApiMsg: (name: string) => `已保存 API 中转站「${name}」`,
    updatedMsg: (name: string) => `已更新「${name}」`,
    deletedMsg: (name: string) => `已删除「${name}」及其加密快照`,
    unifySettingSaved: (on: boolean): string =>
      on ? "已开启：切号时自动统一历史会话可见性" : "已关闭切号时自动统一历史会话",
  },
  enhancements: {
    loading: "正在加载增强注入配置...",
    title: "本地增强注入（CDP 引擎）",
    descPrefix: "仅连接 ",
    descSuffix: " 调试端口，不修改安装包，不碰凭据，不发外网请求",
    applyNowBtn: "立即同步到 AGY",
    savingBtn: "保存中...",
    saveBtn: "保存并生效",
    codexEntryTitle: "Codex 协同入口",
    codexEntryAuto: "自动检测",
    codexEntryShow: "始终显示",
    codexEntryHide: "隐藏",
    codexDetected: "已检测到插件或配置",
    codexNotDetected: "未检测到插件或配置",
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
    quickPhrases: "输入框快捷语",
    quickPhraseDesc: "在 AGY 输入框底栏显示快捷语菜单。",
    quickPhraseHint: "每行一句，调整行序即可排序。",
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
    christmasTitle: "圣诞光学主题特效（Christmas Prism）",
    christmasDesc:
      "为 Antigravity 注入光学棱镜玻璃质感、阻尼弹簧微动效、三层景深飘雪、输入框积雪冰晶、512K 雪景水瓶与空白首页光学看板；关闭开关即无损还原",
    christmasCardTitle: "圣诞光学主题与特效定制",
    christmasApplyBtn: "保存并同步主题",
    christmasPresetLabel: "光学配色预设",
    christmasPresetAurora: "极夜极光松林",
    christmasPresetFireside: "暖炉红金圣诞",
    christmasPresetFrost: "轻装冰雪氛围",
    christmasSnowLabel: "景深飘雪强度",
    christmasSnowOff: "关闭",
    christmasSnowLight: "微雪",
    christmasSnowNormal: "标准",
    christmasSnowHeavy: "大雪",
    christmasModulesLabel: "特效子模块",
    christmasOpticalLabel: "光学棱镜质感 + 阻尼弹簧编排",
    christmasFairyLightsLabel: "输入框积雪与冰霜",
    christmasVialLabel: "512K 圣诞上下文雪景水瓶",
    christmasHomeLabel: "空白首页圣诞光学看板",
    christmasPreviewHint:
      "提示：512K 雪景瓶会直接融入底栏指标胶囊，空白首页自动呈现热力图与主力模型分布。",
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
    handoffTitle: "重试后仍卡住时，新建对话继续",
    handoffDesc: "在原项目新建一次对话，核对工作目录后让它读取原任务记录并继续。",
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
    cdpDesc: "连接 AGY 客户端，供本地增强功能使用",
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
    brandSub: "Local-First AGY Toolkit",
    navUsage: "Usage Stats",
    navAccounts: "Accounts",
    navEnhancements: "Enhancements",
    navCodexReview: "Codex Collaboration",
    navStatus: "Status & Recovery",
    safetyTitle: "Local-First Zero-Risk",
    safetyDesc:
      "No cloud quota probing · No API proxy · Official client only · DPAPI local vault",
    langLabel: "Language",
    trayWatchdogResumed: "Watchdog resumed from system tray",
    trayWatchdogPaused: "Watchdog paused from system tray",
  },
  codexReview: {
    title: "Codex Collaboration",
    environment: "Environment",
    installed: "Plugin installed",
    missing: "Plugin missing",
    check: "Run health check",
    checking: "Checking…",
    checkHint: "The check starts the installed plugin and Codex to read account and model availability.",
    unchecked: "Health check pending",
    ready: "Codex ready",
    notReady: "Codex unavailable",
    binary: "Codex executable",
    version: "Version",
    source: "Source",
    handshake: "Handshake",
    model: "Model",
    foundHistory: "Plugin history count",
    details: "Diagnostic details",
    settings: "Collaboration defaults",
    advanced: "Advanced settings",
    provider: "Model source",
    inherited: "Local Codex",
    customApi: "Custom API",
    invalidApi: "Invalid custom API URL",
    clearInvalidApi: "Clear invalid API and use Local Codex",
    discover: "Fetch models",
    discovering: "Fetching…",
    refreshModels: "Refresh models",
    key: "API key",
    savedKey: "Leave blank to keep saved key",
    searchModels: "Filter models",
    noModels: "No matching models. Enter a model ID manually.",
    activeModel: "Saved default model",
    pending: "Unsaved changes",
    chooseModel: "Model ID",
    apiHint: "Use a Responses-compatible base URL, including its version prefix (e.g. /v1).",
    preferences: "Models and reasoning",
    dispatchHint: "Ask AGY to have Codex review the current plan, review the current changes, or carry out the plan.",
    sandboxWorkspace: "Workspace sandbox",
    sandboxFullAccess: "Full access without sandbox",
    sandboxSafeHint: "Writes are restricted to the target workspace. Network access is disabled by default and can be enabled below. Keep vite/vitest debugging with AGY, and let AGY run final builds during review.",
    sandboxDangerHint: "High risk: Codex runs with full host read/write access during execution. Only enable for trusted repositories when needed.",
    sandboxNetworkDisabled: "Disabled (offline default)",
    sandboxNetworkEnabled: "Enabled (allow network in workspace sandbox)",
    sandboxNetworkOfflineHint: "Network access is disabled by default to reduce outbound access from sandboxed commands.",
    sandboxNetworkEnabledHint: "Allows network access inside the workspace sandbox (such as fetching dependencies) while keeping file writes restricted to the target workspace.",
    sandboxNetworkFullAccessHint: "Full access mode already allows network access; this setting applies when using the workspace sandbox.",
    reuseThreadEnabled: "Enabled (default, split-track thread reuse)",
    reuseThreadDisabled: "Disabled (start a fresh thread every run)",
    reuseThreadEnabledHint: "Reuses one execution thread and one read-only review thread within the same AGY conversation to keep Codex prompt cache hit rate above 90%.",
    reuseThreadDisabledHint: "Starts a brand-new Codex thread for every request for strict context isolation, at the cost of cold-start prompt caching.",
    ephemeralDisabled: "Disabled (default, persist Codex sessions)",
    ephemeralEnabled: "Enabled (ephemeral, omit from Codex Desktop)",
    ephemeralDisabledHint: "Persists bridge threads to ~/.codex/sessions so cross-process thread reuse, CC Switch, and Codex Desktop can all inspect them.",
    ephemeralEnabledHint: "Skips writing ~/.codex/sessions to keep Codex Desktop clean; AgyToolkit still records full Codex usage via the bridge ledger.",
    ephemeralReuseConflictHint: "Note: With Ephemeral enabled, cross-process execution tasks cannot resume prior threads from disk (only in-connection reviews can reuse). Disable Ephemeral for full execution reuse.",
    usageLine: (total: string, hitRate: string, calls: number) =>
      `${total} tokens · ${hitRate}% cache hit · ${calls} calls`,
    save: "Save changes",
    saved: "Collaboration settings saved",
    reload: "Reload",
    reloadDiscard: "Reload and discard changes",
    reset: "Back up and reset…",
    resetPrompt: "This backs up the original file and restores the plugin defaults.",
    confirmReset: "Confirm backup and reset",
    cancel: "Cancel",
    backup: "Backup file",
    loading: "Loading…",
    defaults: "Use default",
    enabled: "Enabled",
    disabled: "Disabled",
    fields: {
      executionSandbox: "Codex execution sandbox",
      executionNetworkAccess: "Workspace sandbox network",
      reuseThread: "Reuse Codex thread per conversation",
      ephemeralThreads: "Ephemeral bridge threads",
      defaultModel: "Default model",
      defaultPlanEffort: "Plan reasoning effort",
      apiBaseUrl: "API Base URL",
      defaultExecutionEffort: "Execution reasoning effort",
      defaultDiffEffort: "Diff reasoning effort",
      defaultDiffMode: "Diff review mode",
      waitSeconds: "Review wait time (seconds)",
      maxHistoryEntries: "History retention (entries)",
      enableHistoryLog: "Record collaboration history",
      allowProjectPolicyOverrides: "Allow project-level policy overrides",
      customInstructions: "Additional review instructions",
      ignorePaths: "Review ignore paths (one per line)",
    },
    mode: { structured: "Structured", adversarial: "Adversarial", native: "Native" },
    unsupported: "The selected model does not list this effort. The saved value is kept until you edit it.",
    history: "Collaboration history",
    refresh: "Refresh history",
    allProjects: "All projects",
    allResults: "All results",
    historyCount: (shown, matches, total) =>
      "Showing " + shown + " · " + matches + " matches · " + total + " in project scope",
    invalidLines: (count) => "Skipped " + count + " invalid history records.",
    truncated: "Counts and filters cover the newest 32 MiB of the file.",
    projectsTruncated: "The project filter lists up to 200 projects.",
    noHistory: "No matching records.",
    columns: { time: "Time", result: "Result", project: "Project", review: "Activity", duration: "Duration" },
    kind: { plan: "Plan", diff: "Diff", followup: "Follow-up", execution: "Implementation" },
    category: { RUNNING: "Running", APPROVE: "Approved", WARN: "Warning", BLOCK: "Issues found", FAILED: "Failed", CANCELLED: "Cancelled", EXECUTED: "Implemented", OTHER: "Other" },
    errors: {
      unknown: "The operation failed.",
      homeUnavailable: "Could not find the user home directory.",
      statePath: "Could not resolve the collaboration settings directory.",
      pluginManifest: "Could not read the plugin version.",
      pluginMissing: "The installed plugin entry script could not be found.",
      configRead: "Could not read the settings file.",
      configTooLarge: "The settings file exceeds 4 MiB.",
      configRoot: "The settings file must contain a JSON object.",
      configJson: "The settings file contains invalid JSON.",
      invalidSetting: "A setting contains an invalid value.",
      configWrite: "Could not write the settings file.",
      configLock: "Could not lock the settings file.",
      configBusy: "Another toolkit instance is saving settings. Try again.",
      configConflict: "The settings file changed on disk. Reload it before saving.",
      configResetUnavailable: "The file no longer needs resetting. Reload the settings.",
      configBackup: "Could not back up the original settings.",
      historyRead: "Could not read the collaboration history.",
      workerFailed: "The background operation ended unexpectedly.",
      apiUrl: "Enter an HTTPS base URL or a local HTTP address.",
      apiKey: "Enter or replace the API key for this address.",
      apiFetch: "Model request failed. Check the endpoint, key and network.",
      apiCatalog: "The endpoint returned an invalid model catalog.",
      healthPlatform: "The health check is unavailable on this platform.",
      nodeMissing: "Could not find node.exe on PATH.",
      healthIo: "The health check process failed to exchange input or output.",
      healthTimeout: "The health check reached 50 seconds and was stopped.",
      healthStart: "Could not launch the health check process.",
      healthPlugin: "The plugin reported a health check failure.",
      healthResponse: "The health check process returned an incomplete response.",
      healthExit: "The health check process exited unexpectedly.",
    },
  },
  usage: {
    title: "Local Usage Statistics",
    descPrefix: "Parses local ",
    descSources: (source: UsageSourceFilter): string => {
      switch (source) {
        case "agy":
          return "AGY DBs";
        case "codex":
          return "Codex sessions & bridge logs";
        case "codex_session":
          return "Codex session logs";
        case "codex_bridge":
          return "Codex bridge logs";
        default:
          return "AGY DBs + Codex sessions & bridge logs";
      }
    },
    descSuffix:
      " in read-only mode without network probing; costs are estimated from local reference prices",
    rangeToday: "Today",
    range24h: "Last 24 Hours",
    range7d: "Last 7 Days",
    range30d: "Last 30 Days",
    rangeAll: "All Time",
    sourceAll: "All Sources",
    sourceAgy: "Antigravity",
    sourceCodex: "Codex All",
    sourceCodexSession: "Codex Session",
    sourceCodexBridge: "Codex Bridge",
    badgeAgy: "AGY Session",
    badgeCodexSession: "Codex Session",
    badgeCodexBridge: "Codex Bridge",
    allModels: "All Models",
    priceTable: "Pricing",
    autoRefresh: "Auto",
    autoRefreshTitle: "Silently refresh local usage stats at the selected interval while this view is visible",
    intervalSec: (sec: number) => `${sec}s`,
    syncing: "Syncing...",
    refresh: "Refresh",
    loadFailed: (err: string) => `Failed to read local usage database: ${err}`,
    pricesSaved: "Model prices saved. Recalculating costs...",
    kpiCost: "Est. API Cost",
    kpiScannedDbs: (n: number) => `Scanned ${n} local conversation DBs`,
    kpiScannedSources: (
      source: UsageSourceFilter,
      agy: number,
      codex: number,
      bridge: number
    ): string => {
      switch (source) {
        case "agy":
          return `AGY ${agy} DBs`;
        case "codex":
          return `Codex ${codex} sessions · Bridge ${bridge} rows`;
        case "codex_session":
          return `Codex ${codex} sessions`;
        case "codex_bridge":
          return `Codex Bridge ${bridge} rows`;
        default:
          return `AGY ${agy} DBs · Codex ${codex} sessions · Bridge ${bridge} rows`;
      }
    },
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
    colCacheRate: "Cache Hit Rate",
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
    tabAgy: "Antigravity",
    tabCodex: "Codex",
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
  codexAccounts: {
    title: "Codex Lightweight Switcher (Keep History)",
    desc: "DPAPI-encrypted vault for official OAuth & API relays; writes back latest token before switching, unifies thread visibility, and edits config.toml losslessly",
    liveOfficial: (email: string | null, plan: string | null) =>
      `Official OAuth${email ? ` · ${email}` : ""}${plan ? ` (${plan.toUpperCase()})` : ""}`,
    liveApi: (url: string | null, model: string | null) =>
      `API Relay${url ? ` · ${url}` : ""}${model ? ` · ${model}` : ""}`,
    liveNone: "No ~/.codex/auth.json detected",
    unifySwitchLabel: "Unify history visibility on switch",
    unifySwitchHint: "Enabled by default: aligns model_provider & clears account scoping in state_5.sqlite so all chats stay visible across accounts (auto-backed up first)",
    autoRestartLabel: "Auto-restart Codex after switch",
    autoRestartHint: "Enabled by default: gracefully closes Codex Desktop before writing auth/config, then relaunches official Codex automatically",
    unifyNowBtn: "Unify History Now",
    addAccountBtn: "Add Account",
    addModalTitle: "Add Codex Account",
    settingsBtn: "Settings",
    filterAll: "All",
    filterOauth: "Official OAuth",
    filterApi: "API Relay",
    activeCurrentBtn: "Active",
    unifyDone: (threads: number, sessions: number) =>
      threads > 0
        ? `Unified ${threads} threads (${sessions} session headers synced)`
        : "All history threads are already unified",
    importCcBtn: "Import cc-switch",
    importingCcBtn: "Importing...",
    importCcDone: (oauth: number, updatedOauth: number, api: number, skipped: number): string => {
      const parts: string[] = [];
      if (oauth > 0 || api > 0) parts.push(`added ${oauth} OAuth + ${api} API profiles`);
      if (updatedOauth > 0) parts.push(`refreshed ${updatedOauth} OAuth vault(s)`);
      if (parts.length === 0) parts.push("all profiles already up to date");
      if (skipped > 0) parts.push(`${skipped} unchanged skipped`);
      return `cc-switch import: ${parts.join(", ")}`;
    },
    restartCodexBtn: "Restart Codex",
    restartingCodexBtn: "Restarting...",
    checkQuotaBtn: "Quota",
    checkingQuotaBtn: "Checking...",
    checkAllQuotasBtn: "Check All Quotas",
    checkingAllQuotasBtn: "Checking...",
    quotaPrimaryLabel: "5h Limit",
    quotaSecondaryLabel: "7d Weekly",
    quotaRemaining: (pct: number): string => `${pct}% left`,
    quotaLimitReached: "Limit Reached",
    quotaCreditsUnlimited: "Unlimited Credits",
    quotaCreditsBalance: (bal: string): string => `Credits ${bal}`,
    quotaResetDone: "Window reset (refresh)",
    quotaResetIn: (dur: string, at: string): string => `Resets in ${dur} (${at})`,
    quotaUpdatedAt: (time: string): string => `Updated ${time}`,
    quotaSingleOk: (name: string): string => `Refreshed official quota for "${name}"`,
    quotaBatchDone: (ok: number, fail: number): string =>
      fail > 0
        ? `Quota check finished: ${ok} succeeded, ${fail} failed`
        : `Refreshed quotas for all ${ok} official accounts`,
    warmupBtnTitle: "Start 5h timer (sends a minimal ephemeral message in an isolated temp dir without switching active account)",
    warmingUpTitle: "Waking up 5h timer in isolated temp dir...",
    warmupDoneMsg: (name: string): string =>
      `Started 5h quota timer for "${name}" and refreshed quota (active account unchanged)`,
    quotaUnstartedHint: " (timer locks after first message)",
    codexRunningBadge: "Codex Running",
    codexStoppedBadge: "Codex Stopped",
    addOauthTab: "Official OAuth",
    addApiTab: "API Relay",
    oauthNamePlaceholder: "Name (optional, defaults to email prefix)",
    oauthNotePlaceholder: "Note (optional, e.g. Main Plus / Backup Pro)",
    captureCurrentBtn: "Capture Current Login",
    officialLoginBtn: "Official Browser Login",
    loggingInBtn: "Waiting for Login...",
    officialLoginHint: "Backs up current auth first, then runs official codex.exe login in browser and encrypts credentials into vault",
    apiNamePlaceholder: "Relay name (e.g. Custom GPT)",
    apiUrlPlaceholder: "Base URL (e.g. https://api.example.com/v1)",
    apiKeyPlaceholder: "API Key (encrypted via DPAPI)",
    apiKeyEditPlaceholder: "Leave empty to keep saved API Key",
    apiModelPlaceholder: "Default model (optional)",
    apiEffortPlaceholder: "Reasoning effort (optional)",
    apiNotePlaceholder: "Note (optional)",
    requiresAuthLabel: "requires_openai_auth = true",
    disableStorageLabel: "disable_response_storage = true",
    addApiBtn: "Save API Profile",
    emptyList: 'No Codex profiles yet. Use "Import cc-switch", "Capture Current Login", or add an API relay above.',
    kindOauthBadge: "Official OAuth",
    kindApiBadge: "API Relay",
    activeBadge: "Active",
    vaultReadyBadge: "Vault Ready",
    vaultEmptyBadge: "No Vault",
    switchBtn: "Switch",
    switchAndRestartBtn: "Switch & Restart",
    switchingBtn: "Switching...",
    recaptureBtn: "Update Vault",
    recaptureTitle: "Update this OAuth profile with current ~/.codex/auth.json",
    editBtn: "Edit",
    saveBtn: "Save",
    cancelBtn: "Cancel",
    deleteBtnTitle: "Delete this Codex profile and its encrypted vault",
    confirmDeleteTitle: (name: string) => `Delete Codex profile "${name}"?`,
    confirmDeleteDesc: (name: string) =>
      `This deletes the local DPAPI vault for "${name}". Your ~/.codex chat history will NOT be deleted.`,
    confirmDeleteBtn: "Confirm Delete",
    switchedMsg: (
      name: string,
      wb: string | null,
      threads: number,
      running: boolean,
      restarted: boolean,
      restartMsg: string | null
    ): string => {
      const parts = [`Switched to "${name}"`];
      if (wb) parts.push(`wrote back latest token for "${wb}"`);
      if (threads > 0) parts.push(`unified ${threads} threads`);
      if (restarted) {
        parts.push("restarted Codex Desktop");
      } else if (restartMsg) {
        parts.push(restartMsg);
      } else if (running) {
        parts.push('click "Restart Codex" if Codex Desktop is open');
      }
      return parts.join("; ");
    },
    autoRestartSettingSaved: (on: boolean): string =>
      on ? "Enabled auto-restart Codex Desktop on switch" : "Disabled auto-restart Codex Desktop on switch",
    capturedMsg: (name: string, email: string | null) =>
      `Saved Codex account "${name}"${email ? ` (${email})` : ""}`,
    loggedInMsg: (name: string, email: string | null) =>
      `Official sign-in succeeded and saved "${name}"${email ? ` (${email})` : ""}`,
    savedApiMsg: (name: string) => `Saved API relay "${name}"`,
    updatedMsg: (name: string) => `Updated "${name}"`,
    deletedMsg: (name: string) => `Deleted "${name}" and its encrypted vault`,
    unifySettingSaved: (on: boolean): string =>
      on ? "Enabled auto history unification on switch" : "Disabled auto history unification on switch",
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
    codexEntryTitle: "Codex Collaboration navigation",
    codexEntryAuto: "Auto-detect",
    codexEntryShow: "Always show",
    codexEntryHide: "Hide",
    codexDetected: "Plugin or configuration detected",
    codexNotDetected: "No plugin or configuration detected",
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
    quickPhrases: "Composer quick phrases",
    quickPhraseDesc: "Show the Quick phrases menu in the AGY composer toolbar.",
    quickPhraseHint: "One phrase per line. Reorder the lines to change the menu order.",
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
    christmasTitle: "Christmas Optical Theme & Effects (Christmas Prism)",
    christmasDesc:
      "Injects optical prism glass, damped-spring motion, multi-depth snowfall, composer snowdrift & frost crystals, a 512K snow-globe context vial, and a Home telemetry card into Antigravity; toggle off to restore losslessly",
    christmasCardTitle: "Christmas Theme Customization",
    christmasApplyBtn: "Save & Sync Theme",
    christmasPresetLabel: "Optical Palette Preset",
    christmasPresetAurora: "Aurora Pine",
    christmasPresetFireside: "Fireside Gold",
    christmasPresetFrost: "Minimal Frost",
    christmasSnowLabel: "Snowfall Density",
    christmasSnowOff: "Off",
    christmasSnowLight: "Light",
    christmasSnowNormal: "Normal",
    christmasSnowHeavy: "Heavy",
    christmasModulesLabel: "Effect Modules",
    christmasOpticalLabel: "Optical Prism Glass + Damped Springs",
    christmasFairyLightsLabel: "Composer Snowdrift & Frost",
    christmasVialLabel: "512K Snow-Globe Context Vial",
    christmasHomeLabel: "Home Christmas Telemetry Card",
    christmasPreviewHint:
      "Tip: The 512K snow vial integrates directly into the bottom metrics capsule, and the empty Home screen displays your activity heatmap and top models.",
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
    handoffTitle: "Continue in a new chat if retries fail",
    handoffDesc: "Open one chat in the project, verify its workspace and continue from the original transcript.",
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
    cdpDesc: "Connects to the AGY client for local enhancements",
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
