# AgyToolkit · Antigravity 本地增强工具箱

<p align="center">
  <strong>简体中文</strong> | <a href="./README_EN.md">English</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?logo=windows" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Built%20with-Tauri%202%20%2B%20Rust%20%2B%20React-24C8DB?logo=tauri" alt="Tauri 2 + Rust + React" />
  <a href="https://github.com/echo6369/agy-toolkit/releases"><img src="https://img.shields.io/github/v/release/echo6369/agy-toolkit?include_prereleases&label=Release" alt="Latest Release" /></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-green" alt="MIT License" /></a>
</p>

> 面向 Windows 用户的 Antigravity（AGY）纯本地桌面伴侣，基于 Tauri 2 + Rust + React 构建。内置**中英双语界面**，通过本地 CDP（`127.0.0.1`）提供完整界面汉化、英文思考过程增量翻译、底栏实时指标胶囊、输入栏快捷短语、文件右键「打开方式 / 文件管理器」、只读用量统计、DPAPI 本地多账号切号、免 TUN 本地代理启动、可选防卡死 Watchdog，以及可选的 **Codex 协同**伴侣管理面板。

## 安全与隐私边界

- **不修改官方安装包**：所有界面增强仅通过本地 `127.0.0.1` CDP 调试端口注入，关闭对应开关即可无损还原，不篡改客户端二进制文件。
- **不搭建 API 反代 / 不探测云端额度**：绝不拿你的 Google OAuth Token 联网查询云端余额或做预热轮询，始终仅启动官方原版 `Antigravity.exe`。
- **凭据本机加密**：多账号快照基于 Windows 原生 `CredReadW` / `CredWriteW` 与 `DPAPI` 本机加密落盘，仅当前 Windows 用户可解密，不上传任何服务器。
- **网络访问透明**：仅在开启「思考过程自动翻译为中文」时按需向公开翻译接口发送当前思考段落文本（不携带任何账号信息）；关闭该开关后全程 0 外网请求。

## 核心功能

### 1. 本地增强注入（CDP 引擎）
- **底部模型栏实时指标胶囊（默认开启）**：在底部模型名称旁实时显示生成速度（TPS）、全会话缓存命中率与上下文占比。
- **界面完整汉化（默认关闭）**：内置 4,500+ 条 Antigravity 界面词典，覆盖设置页、侧边栏、菜单与弹窗；开启后即时生效，关闭可无损还原英文。
- **思考过程自动翻译为中文（默认关闭）**：按段落增量翻译英文思考过程，已译段落锁定不闪烁，自动保护行内代码标识符并支持一键切换原文。
- **输入栏快捷短语（默认关闭）**：在 AGY 对话输入栏工具条注入自定义快捷短语菜单，支持自由增删与排序。
- **文件右键菜单（默认关闭）**：在聊天文件胶囊、产物卡片、Diff 与路径上右键，支持在文件管理器中定位、自动探测本机 IDE / 终端并打开（支持自定义程序路径与参数模板）、复制内容与另存为。
- **关闭主窗口时常驻系统托盘（默认关闭）**：按需开启后关闭窗口自动最小化到托盘，保持后台 CDP 同步、翻译桥接与右键通道可用，托盘菜单支持快速开关防卡死或彻底退出。
- **防卡死自动恢复 Watchdog（默认关闭）**：按需开启后在底栏展示守护胶囊与多会话监控，自动区分命令运行态与真卡死，超时前弹出可取消倒计时，并具备单任务累计熔断上限，避免异常重试消耗额度。
- **免 TUN 本地代理启动（默认关闭）**：支持自动跟随 Windows 系统代理或手动指定本地代理端口（支持常用端口快捷填充与本地 TCP 端口自检）。通过 AgyToolkit 重启或切号拉起官方客户端时，向整个进程树（含后台 Language Server）注入标准代理环境变量与 Chromium 启动参数（可选 `--disable-quic`），并自动放行 `127.0.0.1` 回环，无需开启全局 TUN 虚拟网卡。

### 2. 本地用量统计
- 以只读模式（`SQLITE_OPEN_READ_ONLY`）扫描 `~/.gemini/antigravity/conversations/*.db`，支持定时静默自动刷新。
- 展示估算成本、总请求数、输入/输出/缓存读写 Tokens、缓存命中率、24 小时柱状图，以及单次请求的生成速度（TPS）与首字耗时（TTFT）。
- 支持按时间范围（当天 / 7 天 / 30 天 / 全部）与模型筛选，支持自定义各模型本地参考单价。

### 3. 本地多账号管理
- 使用 Windows `DPAPI` 本机加密保存多个 Antigravity 账号凭据快照，切号前自动回写当前最新凭据。
- 支持备注、色标区分以及本地「预计重试时间」倒计时提醒（到点系统气泡通知，纯本地计算不联网）。

### 4. Codex 协同管理面板（可选伴侣界面）
- 为独立 AGY 插件 [`agy-codex-bridge`](https://github.com/echo6369/agy-codex-bridge) 提供可视化配置与观测面板：支持配置默认模型、自定义兼容 Responses API 的服务端点（API Key 使用 Windows `DPAPI` 加密保存）、方案/代码审核与执行推理档位、执行沙箱与联网开关、浏览协同历史记录，以及一键环境体检。
- **需单独安装**：AgyToolkit 仅包含该管理界面，**不内置**插件本体或 Codex CLI。若要使用 Codex 协同能力，需单独安装 `agy-codex-bridge` 插件（至 `~/.gemini/config/plugins/agy-codex-bridge`）及 Node.js / Codex CLI。
- **无打扰自动探测**：入口默认设为「自动检测」，仅当本机检测到 `agy-codex-bridge` 插件或 `~/.agy-codex-bridge/config.json` 时才显示左侧菜单（也可在「增强注入」中手动设为始终显示或隐藏）。

### 5. 运行状态与自救诊断
- 一览官方客户端路径与版本号、进程数、本地 CDP 调试端口连接状态、用量数据库最后更新时间与后台会话监控状态。
- 支持一键安全重启当前 Antigravity 实例。

### 6. 中英双语界面（中文 / English）
- 侧边栏内置中英文界面一键切换，首次启动自动匹配系统语言并持久化保存偏好。

## 使用前提

1. 操作系统：**Windows 10 / 11（64 位）**，需已安装官方 Antigravity 客户端（系统需自带 WebView2 Runtime）。
2. 启动 Antigravity 时需启用本地远程调试端口（`--remote-debugging-port=0`），也可直接在 AgyToolkit 中点击「安全重启当前 AGY 实例」自动以调试端口拉起官方客户端。

## 下载与安装

前往 [GitHub Releases](https://github.com/echo6369/agy-toolkit/releases) 页面下载最新版本的 Windows 安装包：

- **推荐**：`AgyToolkit_x.x.x_x64-setup.exe`（NSIS 安装程序，体积更小）
- **可选**：`AgyToolkit_x.x.x_x64_en-US.msi`（Windows MSI 安装包）

> **关于 Windows SmartScreen 提示**：由于本项目为个人开源软件，尚未购买商业代码签名证书，首次运行安装包时 Windows 可能会提示「已保护你的电脑」。可点击 **「更多信息」→「仍要运行」**，或按下方步骤自行从源码构建。

## 本地开发与构建

环境要求：[Node.js](https://nodejs.org/) 18+、[Rust](https://www.rust-lang.org/)（stable）以及 Windows WebView2 Runtime。

```bash
# 安装前端依赖
npm install

# 启动开发环境
npm run tauri dev

# 构建 Windows 安装包（产物位于 src-tauri/target/release/bundle/）
npm run tauri build
```

## 开源协议

本项目基于 [MIT License](./LICENSE) 开源。

## 免责声明

本项目为第三方开源本地辅助工具，与 Google / Antigravity 官方无任何隶属关系。请在遵守相关软件使用条款的前提下自愿使用。
