# AI 工具识别目录与签名核验说明

- 目录规则版本（`Shared/Tools.json` `revision`）：`2026.12.25.1`
- 最近复核日期：`2026-12-25`；共 **95** 个条目，覆盖国内外主流桌面 AI 客户端、网页 AI 工具、AI IDE/编程助手、CLI 编码智能体及常见 AI 创作/研究平台。
- 本表由 `Shared/Tools.json` 生成，支持状态与共享引擎 `Tool::effective_support()` 一致。

## 三态签名核验规则

- **已确认（Verified）**：进程候选名/Bundle ID/可执行文件名匹配目录规则，**且**系统级代码签名校验通过（macOS `SecStaticCodeCheckValidity`；Windows `WinVerifyTrust` Authenticode 链验证），**且**签名发行者与目录声明的 Team ID（Mac）或证书 Subject CN（Windows）匹配。只有已确认身份才计为桌面 AI 使用访问记录。
- **待核验（Pending）**：命中已知 AI 候选身份，但出现以下任一情况：签名无效或缺失（`signature_invalid`）、目录尚未配置官方发行者（`publisher_unconfigured`）、签名有效但发行者不匹配（`publisher_mismatch`，含仿冒或二次打包风险）。此时只记录 `ai.pending` / `ai.pendingEnded` 待核验区间，**绝不计入 AI 使用访问记录**，报告中作为“待核验”说明而非使用证据，也不作为对学生不利的指控。
- **非 AI / 无记录（None）**：未命中候选规则。管理软件与通用宿主/运行时（CC Switch、Cockpit Tools、VS Code `Code.exe`、`cmd.exe`、`powershell.exe`、`pwsh.exe`、`node.exe`、`python.exe`、Windows Terminal 等）在共享追踪器入口直接排除，永不作为 AI 使用证据。后台本地模型守护进程（如 `ollama.exe`）也不作为前台 AI 使用证据。
- Windows 候选按精确 `.exe` 主名（stem）匹配，不依赖本地化的 ProductName；`windows_signers` 支持同一工具配置多个官方发行者 CN（证书轮换、历史签名、国内/国际地区变体），单条新签名不匹配时进入待核验而不是信任陌生签名。

## CLI 识别边界

命令行与插件型工具（如 Claude Code、Codex CLI、Kimi CLI、Qoder CLI、Pi、Oh My Pi、Crush、Grok Build CLI，以及 IDE 插件类 GitHub Copilot 等，共 23 个条目）与 node、python 等通用运行时混同，且命令行参数属于敏感信息不予采集。因此这类工具一律标记为 `unconfirmable`：**不通过进程名或命令行参数猜测 AI 使用**，仅允许用户在录制后通过“用户主动补记”如实补充，并在报告中与自动观察区分。

## 品牌更名与地区变体合并说明

- **Cursor → Grok Build**：官方公告 Cursor 于 2026-11-30 并入 Grok Build 品牌（`https://grok.com/news/cursor-is-now-grok-build`）。新版桌面安装包主程序仍为 `Cursor.exe`（已实测内层签名 `Anysphere, Inc.`），合并计入 `Cursor` 条目，避免新旧品牌重复计数；Grok Build 终端 TUI 另列 `Grok Build CLI`（仅用户主动补记）。
- **Windsurf → Devin Desktop**：Windsurf 桌面 IDE 已更名 Devin Desktop（`https://devin.ai/desktop`）；本地桌面规则保留在 `Windsurf` 条目。云端 Devin 网页代理单独使用 `Devin` 条目（`app.devin.ai`），避免云端网页活动被误标为本地 IDE。
- **地区变体与共享宿主**：`Trae`（含 `Trae.exe`、`Trae CN.exe`、`TRAE SOLO CN.exe` 及对应 Mac 身份）、`WorkBuddy`（国内版与 WorkBuddy AI 国际版 Mac 身份）合并同一工具条目并支持多发行者签名；`Qoder` / `Qoder IDE` / `Qoder CN` / `Qoder CN IDE` 等主程序 exe 互不相同的产品分开计数。

## 网页与桌面覆盖说明

- 网页识别覆盖国内外对话、搜索、研究、写作、多模态与创作平台（93 条路径规则、47 个网页工具，涉及多个官方域名），仅在用户明确授予该站点权限、扩展心跳在线且存在可见录制会话时采样前台匹配结果；不采集网页正文、普通浏览历史、隐私标签、原始按键或凭据。
- 已核验 macOS 桌面身份（`codesign --deep --strict` 或本机 `SecCode` 验证 + 官方 Developer ID 证书链 + 固定 Team ID，共 26 个工具）：Antigravity、ChatGPT、Chatbox、Cherry Studio、Claude、CodeBuddy、CodeBuddy CN、Codex、DeepSeek Harness、Gemini、Kimi、Kimi Code、KimiCU、Poe、Qoder、Qoder CN、QoderWork CN、T3 Code、Trae、WorkBuddy、ZCode、Zed、千问、智谱清言、腾讯元宝、豆包。
- 已核验 Windows 桌面身份（官方安装包解出内层主程序 exe，实测 `Get-AuthenticodeSignature` Status=`Valid` 且带内嵌签名，CN 匹配，共 25 个工具）：Chatbox、Cherry Studio、CodeBuddy CN、Cursor、DeepSeek Harness、DuMate、Gemini、Grok Bot、Kimi、Kimi Code、MiniMax Code、MiniMax Hub、Poe、Qoder、Qoder CN、Qoder CN IDE、Qoder IDE、QoderWork、QoderWork CN、Trae、WorkBuddy、ZCode、千问、智谱清言、腾讯元宝。

## 工具支持矩阵

| 工具 | macOS | Windows | 网页（扩展授权会话内） | CLI/插件 | 核验来源与备注 |
| --- | --- | --- | --- | --- | --- |
| Adobe Firefly | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://firefly.adobe.com/ |
| Aider | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://aider.chat/（核验：2026-12-24） |
| Antigravity | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://antigravity.google/ |
| AnythingLLM | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://anythingllm.com/（核验：2026-12-24） |
| Bionic | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | https://lmstudio.ai/bionic；https://bionic-installers.lmstudio.ai/darwin/arm64/1.2.9-2/Bionic-1.2.9-2-arm64.dmg |
| Bolt | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://bolt.new/ |
| Chatbox | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://chatboxai.app/；https://download.chatboxai.app/releases/Chatbox-1.25.1-arm64.dmg；win inner Authenticode verification (2026-12-24)（核验：2026-12-25） |
| ChatGPT | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://chatgpt.com/ |
| Cherry Studio | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://github.com/CherryHQ/cherry-studio/releases；win inner Authenticode verification (2026-12-24)（核验：2026-12-25） |
| Claude | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://claude.ai/ |
| Claude Code | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://claude.com/product/claude-code |
| CodeBuddy | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://www.codebuddy.ai/ide/；https://codebuddy-1328495429.cos.accelerate.myqcloud.com/aiide/darwin-arm64/CodeBuddy-darwin-arm64-4.12.2.41207131-425ab70e.zip（核验：2026-12-25） |
| CodeBuddy CN | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://copilot.tencent.com/ide/；https://acc-1258344699.cos.accelerate.myqcloud.com/aiide/darwin-arm64/CodeBuddy-darwin-arm64-5.0.0.45707234-80058dbc-cn.zip；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (codebuddy-cn, 2026-12-25)（核验：2026-12-25） |
| Codex | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://openai.com/codex/ |
| Codex CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://openai.com/codex/（核验：2026-12-24） |
| Consensus | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://consensus.app/ |
| Crush | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://github.com/charmbracelet/crush（核验：2026-12-25） |
| Cursor | 候选待核验（仅 Pending） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | https://cursor.com/；https://grok.com/news/cursor-is-now-grok-build；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (cursor, 2026-12-25)（核验：2026-12-25） |
| DeepL Write | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://www.deepl.com/write |
| DeepSeek | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://www.deepseek.com/ |
| DeepSeek Harness | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://download.deepseek.com/desktop/dsh-latest-macos-arm64.dmg；https://download.deepseek.com/desktop/dsh-latest-windows-x64.exe；win-staged Authenticode inner verification (2026-12-24)（核验：2026-12-25） |
| Devin | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://devin.ai/；https://app.devin.ai/ |
| DuMate | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://dumate.baidu.com/；https://dumate-app-public.cdn.bcebos.com/release-info/artifacts-update/DuMate-Setup-1.0.104-x64.exe；VM local Authenticode verification of official installer (dumate, 2026-12-25)（核验：2026-12-25） |
| Elicit | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://elicit.com/ |
| Gamma | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://gamma.app/ |
| Gemini | 已核验（签名匹配） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | https://gemini.google.com/；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (gemini, 2026-12-25)（核验：2026-12-25） |
| Gemini CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://github.com/google-gemini/gemini-cli（核验：2026-12-24） |
| Genspark | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://www.genspark.ai/ |
| GitHub Copilot | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不可自动确认（仅用户主动补记） | https://github.com/copilot（核验：2026-12-25） |
| Google AI Studio | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://aistudio.google.com/ |
| Grok | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://grok.com/ |
| Grok Bot | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://x.ai/bot；https://grok.com/product/download；winget:xAI.GrokBot（核验：2026-12-25） |
| Grok Build CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://grok.com/；https://grok.com/news/cursor-is-now-grok-build；https://cursor.com/（核验：2026-12-25） |
| Hermes Agent | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://hermes-agent.nousresearch.com/；https://hermes-agent.nousresearch.com/docs |
| Ideogram | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://ideogram.ai/ |
| Jan | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | https://jan.ai/；https://docs.jan.ai/desktop；https://formulae.brew.sh/cask/jan |
| Kimi | 已核验（签名匹配） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | codesign local /Applications/Kimi.app (version verified 2026-12-24)；https://www.kimi.com/；win-staged Authenticode inner verification (2026-12-24)（核验：2026-12-25） |
| Kimi CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://github.com/MoonshotAI/kimi-cli（核验：2026-12-25） |
| Kimi Code | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://code.kimi.com/kimi-code/desktop/download/KimiCode-mac-arm64.dmg；win-staged Authenticode inner verification (2026-12-24)（核验：2026-12-25） |
| KimiCU | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | codesign local /Applications/KimiCU.app strict verification (2026-12-24)（核验：2026-12-24） |
| Kiro | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://kiro.dev/ |
| Le Chat | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://chat.mistral.ai/ |
| LM Studio | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://lmstudio.ai/（核验：2026-12-24） |
| LobeChat | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://lobehub.com/（核验：2026-12-24） |
| Lovable | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://lovable.dev/ |
| Manus | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://manus.im/ |
| Microsoft Copilot | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://copilot.microsoft.com/ |
| Midjourney | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://www.midjourney.com/ |
| MiniMax | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://www.minimax.io/ |
| MiniMax Code | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://code.minimax.io/about；win inner Authenticode verification (2026-12-24)（核验：2026-12-25） |
| MiniMax Hub | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://www.minimax.io/；https://hub.minimax.io/；win inner Authenticode verification (2026-12-24)（核验：2026-12-25） |
| Muse | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | — |
| NotebookLM | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://notebooklm.google/ |
| Office 内的 Copilot | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | https://copilot.microsoft.com/ |
| Oh My Pi | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://omp.sh/；https://github.com/can1357/oh-my-pi（核验：2026-12-25） |
| Ollama | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | https://ollama.com/；https://docs.ollama.com/quickstart；https://formulae.brew.sh/cask/ollama-app |
| OpenClaw | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://openclaw.ai/；https://github.com/openclaw/openclaw-windows-node |
| OpenCode | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://opencode.ai/product（核验：2026-12-24） |
| Orca | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | https://orca.dev/docs |
| Perplexity | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://www.perplexity.ai/ |
| Pi | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://pi.dev/；https://github.com/earendil-works/pi（核验：2026-12-25） |
| Poe | 已核验（签名匹配） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | https://poe.com/；https://desktop-app.poecdn.net/updates/darwin_arm64/1.1.48.zip；winget:Quora.Poe（核验：2026-12-25） |
| Qoder | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://qoder.com/；https://docs.qoder.com/cli/overview；https://download.qoder.com/qoder-app/releases/0.6.12/Qoder-mac-arm64.zip；win-staged Authenticode inner verification (2026-12-24)；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (qoder-ide, 2026-12-25)（核验：2026-12-25） |
| Qoder CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://qoder.com/；https://docs.qoder.com/cli/overview（核验：2026-12-25） |
| Qoder CN | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://qoder.cn/；https://static.qoder.com.cn/qoder-app/releases/0.6.12/Qoder-CN-mac-arm64.zip；win inner Authenticode verification (2026-12-24)（核验：2026-12-25） |
| Qoder CN IDE | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://qoder.cn/；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (qoder-ide-cn, 2026-12-25)（核验：2026-12-25） |
| Qoder IDE | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://qoder.com/；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (qoder-ide, 2026-12-25)（核验：2026-12-25） |
| QoderWork | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://qoder.com/qoderwork；https://download.qoder.com.cn/qoder-work/releases/latest/QoderWork-Setup-User-x64.exe；win inner Authenticode verification (2026-12-24)（核验：2026-12-25） |
| QoderWork CN | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://static.qoder.com.cn/qoder-work-cn/releases/latest/QoderWorkCN-arm64.dmg；https://static.qoder.com.cn/qoder-work-cn/releases/latest/QoderWorkCN-Setup-User-x64.exe（核验：2026-12-24） |
| QuillBot | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://quillbot.com/ |
| Qwen | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://chat.qwen.ai/ |
| Qwen Code | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://github.com/QwenLM/qwen-code（核验：2026-12-24） |
| Runway | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://runwayml.com/ |
| SciSpace | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://scispace.com/ |
| Sora | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://sora.com/ |
| Suno | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://suno.com/ |
| T3 Code | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://t3.codes/；https://github.com/pingdotgg/t3code；https://github.com/pingdotgg/t3code/releases/download/v0.1.17/T3-Code-0.1.17-arm64.dmg（核验：2026-12-25） |
| Trae | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://www.trae.ai/；https://lf-cdn.trae.com.cn/obj/trae-com-cn/pkg/app/releases/stable/2.3.122315/darwin/TRAE_CN-darwin-arm64.dmg；winget:ByteDance.Trae；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (traework-cn, 2026-12-25)；inner EXE extracted and verified via VM WinVerifyTrust/Authenticode (trae-cn, 2026-12-25)（核验：2026-12-25） |
| v0 | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://v0.app/ |
| Windsurf | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://windsurf.com/；https://devin.ai/desktop |
| WorkBuddy | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | codesign local /Applications/WorkBuddy.app and user read-only package metadata (2026-12-24)；https://www.workbuddy.cn/；https://codebuddy-1328495429.cos.accelerate.myqcloud.com/workbuddy/saas/darwin-arm64/WorkBuddy-darwin-arm64-5.13.4.47406245-82cc282b.dmg；https://download.codebuddy.cn/workbuddy/saas/darwin-arm64/WorkBuddy-darwin-arm64-5.13.2.46730741-396a5079.dmg；VM local Authenticode verification of official installer (workbuddy-cn, 2026-12-25)（核验：2026-12-25） |
| ZCode | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | https://zcode.z.ai/en/；https://github.com/zai-org/zcode；https://cdn-zcode.z.ai/zcode/electron/releases/4.2.1/macos-arm64/ZCode-4.2.1-mac-arm64.dmg；VM local Authenticode verification of official installer (zcode, 2026-12-25)（核验：2026-12-25） |
| Zed | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://zed.dev/；https://github.com/zed-industries/zed/releases；https://github.com/zed-industries/zed/releases/download/v1.33.0/Zed-aarch64.dmg（核验：2026-12-25） |
| 千问 | 已核验（签名匹配） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | https://www.qianwen.com/；https://qianwen-portal-cdn.tongyi.com/native/app/2.3.1/darwin/universal/qwenclient_setup_2.3.1.2602272247.dmg；win-staged Authenticode inner verification (2026-12-24)（核验：2026-12-25） |
| 即梦 AI | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://jimeng.jianying.com/ |
| 可灵 AI | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://klingai.com/ |
| 扣子 | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://www.coze.cn/ |
| 文心 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://wenxin.baidu.com/ |
| 智谱清言 | 已核验（签名匹配） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | https://chatglm.cn/；https://sfile.chatglm.cn/apk/xinyu/windows/chatglm_2.0.9_universal.dmg；win-staged Authenticode inner verification (2026-12-24)（核验：2026-12-25） |
| 海螺 AI | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://hailuoai.com/ |
| 百度文库 AI | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://wenku.baidu.com/ |
| 秘塔 AI 搜索 | 不支持自动识别 | 不支持自动识别 | 已核验（官方站点规则） | 不支持自动识别 | https://metaso.cn/ |
| 腾讯元宝 | 已核验（签名匹配） | 已核验（签名匹配） | 已核验（官方站点规则） | 不支持自动识别 | https://yuanbao.tencent.com/；https://cdn-hybrid-prod.hunyuan.tencent.com/Desktop/official/ba264ab6cc72d261ad397b2b6aa47267/yuanbao_2.98.0.607_universal.dmg；win-staged Authenticode inner verification (2026-12-24)（核验：2026-12-25） |
| 讯飞星火 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://xinghuo.xfyun.cn/ |
| 豆包 | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（官方站点规则） | 不支持自动识别 | https://www.doubao.com/；https://www.bytedance.com/newsroom/introducing-doubao-work?locale=zh；https://lf-flow-web-cdn.doubao.com/obj/flow-doubao/doubao_pc/2.41.16/Doubao_universal_2.41.16.dmg（核验：2026-12-25） |

## 已核验桌面签名身份明细

以下仅为已实测固定的发行者身份；同一工具可拥有多个官方身份。

### macOS（Bundle ID / 可执行文件 / Team ID）

- **Antigravity**：`com.google.antigravity` / `Antigravity` / `EQHXZ8M8AV`
- **Chatbox**：`xyz.chatboxapp.app` / `Chatbox` / `YJ5GSB3AMW`
- **ChatGPT**：`com.openai.codex` / `ChatGPT` / `2DC432GLL2`；`com.openai.chat` / `ChatGPT` / `2DC432GLL2`；`com.openai.chat` / `ChatGPT Classic` / `2DC432GLL2`
- **Cherry Studio**：`com.kangfenmao.CherryStudio` / `Cherry Studio` / `87242QY66T`
- **Claude**：`com.anthropic.claudefordesktop` / `Claude` / `Q6L2SF6YDW`
- **CodeBuddy**：`com.tencent.codebuddy` / `Electron` / `FN2V63AD2J`
- **CodeBuddy CN**：`com.tencent.codebuddycn` / `Electron` / `FN2V63AD2J`
- **Codex**：`com.openai.codex` / `Codex` / `2DC432GLL2`
- **DeepSeek Harness**：`com.deepseek.dsh` / `DeepSeek Harness` / `NAN929V4UM`
- **Gemini**：`com.google.GeminiMacOS` / `Gemini` / `EQHXZ8M8AV`
- **Kimi**：`com.moonshot.kimichat` / `Kimi` / `2J9472RW75`
- **Kimi Code**：`com.kimi.code.desktop` / `Kimi Code` / `2J9472RW75`
- **KimiCU**：`ai.kimi.cu` / `kimi-cu` / `2J9472RW75`
- **Poe**：`com.quora.poe.electron` / `Poe` / `FGJBMX4XZF`
- **Qoder**：`com.qoder.app` / `Qoder` / `B6U242QL73`
- **Qoder CN**：`com.qodercn.app` / `Qoder CN` / `9DFNGU9AK5`
- **QoderWork CN**：`com.qoder.work.cn` / `QoderWork CN` / `9DFNGU9AK5`
- **T3 Code**：`com.t3tools.t3code` / `T3 Code (Beta)` / `ARK85ZXQ4Z`
- **Trae**：`cn.trae.app` / `Electron` / `CG2SCM6AV5`
- **WorkBuddy**：`com.tencent.workbuddy.mac` / `Electron` / `FN2V63AD2J`；`com.workbuddy.workbuddy-ai` / `Electron` / `FN2V63AD2J`
- **ZCode**：`dev.zcode.app` / `ZCode` / `8A5X4JJ39T`
- **Zed**：`dev.zed.Zed` / `zed` / `MQ55VZLNZQ`
- **千问**：`com.alibaba.tongyi` / `Qianwen` / `8T9NQJXDU3`
- **智谱清言**：`com.zhipu.chatglm` / `智谱清言` / `8A5X4JJ39T`
- **腾讯元宝**：`com.tencent.yuanbao` / `yuanbao` / `88L2Q4487U`
- **豆包**：`com.bot.pc.doubao` / `Doubao` / `96L78H6LMH`

### Windows（内层主程序 stem / Authenticode CN）

- **Chatbox**：候选 stem `Chatbox.exe`；已核验发行者 CN `Mediocre, LLC`
- **Cherry Studio**：候选 stem `Cherry Studio.exe`；已核验发行者 CN `上海千彗科技有限公司`
- **CodeBuddy CN**：候选 stem `CodeBuddy CN.exe`；已核验发行者 CN `Tencent Technology (Shenzhen) Company Limited`
- **Cursor**：候选 stem `Cursor.exe`；已核验发行者 CN `Anysphere, Inc.`
- **DeepSeek Harness**：候选 stem `DeepSeek Harness.exe`；已核验发行者 CN `Hangzhou DeepSeek Artificial Intelligence Co., Ltd.`
- **DuMate**：候选 stem `DuMate.exe`；已核验发行者 CN `Beijing Baidu Netcom Science and Technology Co., Ltd.`
- **Gemini**：候选 stem `Gemini.exe`、`Google Gemini.exe`；已核验发行者 CN `Google LLC`
- **Grok Bot**：候选 stem `Grok Bot.exe`；已核验发行者 CN `Anysphere, Inc.`
- **Kimi**：候选 stem `Kimi.exe`；已核验发行者 CN `北京月之暗面科技有限公司`
- **Kimi Code**：候选 stem `Kimi Code.exe`；已核验发行者 CN `NOVASCENT PRIVATE LIMITED`
- **MiniMax Code**：候选 stem `MiniMax Code.exe`；已核验发行者 CN `上海稀宇科技有限公司`
- **MiniMax Hub**：候选 stem `MiniMax Hub.exe`；已核验发行者 CN `NANONOBLE PTE. LTD.`
- **Poe**：候选 stem `Poe.exe`；已核验发行者 CN `Quora, Inc.`
- **Qoder**：候选 stem `Qoder.exe`；已核验发行者 CN `BRIGHT ZENITH PRIVATE LIMITED`
- **Qoder CN**：候选 stem `Qoder CN.exe`；已核验发行者 CN `Alibaba Cloud Computing Co., Ltd.`
- **Qoder CN IDE**：候选 stem `Qoder CN IDE.exe`；已核验发行者 CN `Alibaba Cloud Computing Co., Ltd.`
- **Qoder IDE**：候选 stem `Qoder IDE.exe`；已核验发行者 CN `BRIGHT ZENITH PRIVATE LIMITED`
- **QoderWork**：候选 stem `QoderWork.exe`；已核验发行者 CN `BRIGHT ZENITH PRIVATE LIMITED`
- **QoderWork CN**：候选 stem `QoderWork CN.exe`；已核验发行者 CN `Alibaba Cloud Computing Co., Ltd.`
- **Trae**：候选 stem `Trae.exe`、`Trae CN.exe`、`Trae Solo.exe`、`TRAE SOLO CN.exe`；已核验发行者 CN `SPRING (SG) PTE. LTD`、`北京引力弹弓科技有限公司`、`北京春田知韵科技有限公司`
- **WorkBuddy**：候选 stem `WorkBuddy.exe`；已核验发行者 CN `Tencent Technology (Shenzhen) Company Limited`
- **ZCode**：候选 stem `ZCode.exe`；已核验发行者 CN `北京智谱华章科技股份有限公司`
- **千问**：候选 stem `Qianwen.exe`、`千问.exe`、`通义千问.exe`；已核验发行者 CN `ALIBABA (CHINA) NETWORK TECHNOLOGY CO.,LTD.`
- **智谱清言**：候选 stem `ChatGLM.exe`、`智谱清言.exe`；已核验发行者 CN `北京智谱华章科技股份有限公司`
- **腾讯元宝**：候选 stem `Yuanbao.exe`、`腾讯元宝.exe`；已核验发行者 CN `Tencent Technology (Shenzhen) Company Limited`

## 未验证限制说明

- 标记为“候选待核验（仅 Pending）”的平台规则，尚未固定官方签名 CN/Team ID 或仅部分候选 stem 完成内层签名实测；这类候选即使在用户电脑上出现，也只产生 `ai.pending` 待核验区间，不会被确认为 AI 使用，也不影响用户对实际使用情况的主动补记。
- 因官方安装包 CDN/Cloudflare 403、连接重置或下载超时未能完成内层解包验签的桌面目标（例如 ChatGPT Windows 安装包返回 403、豆包与讯飞星火桌面安装包为加壳/非标准封包未能提取内层 exe、Genspark Super App 未找到可直连官方安装包、部分 GitHub Releases / 国际 CDN 客户端下载中断等），**一律不预填猜测的 CN 或 Team ID**，保留为候选待核验或未验证。
- Ollama 仅考虑桌面 GUI 主程序身份（若后续核验通过），其后台守护进程与 CLI `ollama.exe` 已被显式列入宿主/守护进程排除项，永不作为 AI 前台证据。Perplexity Comet 属于通用浏览器，不纳入桌面 AI 识别规则。
- Firefox 当前未在测试机安装，未做真实浏览器联测；Safari 扩展自动开启受系统签名与手动开关限制，相关限制在测试记录中如实列出。
