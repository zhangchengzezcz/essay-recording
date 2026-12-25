# AI 工具识别目录与签名核验说明

- 目录规则版本（`Shared/Tools.json` `revision`）：`2026.12.24.1`
- 最近复核日期：`2026-12-24`；共 **68** 个条目，覆盖国内外主流桌面 AI 客户端、网页 AI 工具、AI IDE/编程助手、CLI 编码智能体及常见 AI 创作/研究平台。
- 本表由 `Shared/Tools.json` 生成，支持状态与共享引擎 `Tool::effective_support()` 一致。

## 三态签名核验规则

- **已确认（Verified）**：进程候选名/Bundle ID/可执行文件名匹配目录规则，**且**系统级代码签名校验通过（macOS `SecStaticCodeCheckValidity`；Windows `WinVerifyTrust` Authenticode 链验证），**且**签名发行者与目录声明的 Team ID（Mac）或证书 Subject CN（Windows）匹配。只有已确认身份才计为桌面 AI 使用访问记录。
- **待核验（Pending）**：命中已知 AI 候选身份，但出现以下任一情况：签名无效或缺失（`signature_invalid`）、目录尚未配置官方发行者（`publisher_unconfigured`）、签名有效但发行者不匹配（`publisher_mismatch`，含仿冒或二次打包风险）。此时只记录 `ai.pending` / `ai.pendingEnded` 待核验区间，**绝不计入 AI 使用访问记录**，报告中作为“待核验”说明而非使用证据，也不作为对学生不利的指控。
- **非 AI / 无记录（None）**：未命中候选规则。管理软件与通用宿主/运行时（CC Switch、Cockpit Tools、VS Code `Code.exe`、`cmd.exe`、`powershell.exe`、`pwsh.exe`、`node.exe`、`python.exe`、Windows Terminal 等）在共享追踪器入口直接排除，永不作为 AI 使用证据。后台本地模型守护进程（如 Ollama daemon）也不作为前台 AI 使用证据。
- Windows 系统目录中仅靠目录签名（catalog-only）的系统组件（如部分 `notepad.exe`）不会通过内嵌 Authenticode 检查；第三方 AI 桌面客户端均使用内嵌签名。`publisher_unconfigured` 条目属于已明确识别的候选但官方签名尚未实测固定，按保守原则全部进入待核验而非直接确认。

## CLI 识别边界

Claude Code、Codex CLI、Qwen Code、Gemini CLI、OpenCode、Aider 等命令行工具与通用运行时（node、python）混同，且命令行参数属于敏感信息不予采集。因此 CLI 一律标记为 `unconfirmable`：**不通过进程名或命令行参数猜测 AI 使用**，仅允许用户在录制后通过“用户主动补记”如实补充，并在报告中与自动观察区分。

## 网页与桌面覆盖说明

- 网页识别覆盖国内外对话、搜索、研究、写作、多模态与创作平台（46 个站点规则），仅在用户明确授予该站点权限、扩展心跳在线且存在可见录制会话时采样前台匹配结果；不采集网页正文、普通浏览历史、隐私标签、原始按键或凭据。
- 本机实测验证的 macOS 客户端（codesign `--deep --strict` + Team ID）：ChatGPT、ChatGPT Classic、Claude、Gemini、Antigravity、Kimi、KimiCU、WorkBuddy，以及官方 DMG 只读挂载验证的 QoderWork CN、DeepSeek Harness、Kimi Code、Cherry Studio。
- Windows 桌面端目前仅 QoderWork CN 已核验内层 exe 的 Authenticode 签名 CN；其余已知 Windows 候选 exe 名作为候选规则保留，统一进入 Pending 待核验区间，避免未核实签名误判为已确认 AI 使用。

## 工具支持矩阵

| 工具 | macOS | Windows | 网页（扩展授权会话内） | CLI | 核验来源与备注 |
| --- | --- | --- | --- | --- | --- |
| Adobe Firefly | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://firefly.adobe.com/ |
| Aider | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://aider.chat/（核验：2026-12-24） |
| Antigravity | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://antigravity.google/ |
| AnythingLLM | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://anythingllm.com/（核验：2026-12-24） |
| Bolt | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://bolt.new/ |
| Chatbox | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://chatboxai.app/（核验：2026-12-24） |
| ChatGPT | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://chatgpt.com/ |
| Cherry Studio | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://github.com/CherryHQ/cherry-studio/releases（核验：2026-12-24） |
| Claude | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://claude.ai/ |
| Claude Code | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://claude.com/product/claude-code |
| Codex | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://openai.com/codex/ |
| Codex CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://openai.com/codex/（核验：2026-12-24） |
| Consensus | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://consensus.app/ |
| Cursor | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://cursor.com/ |
| DeepL Write | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://www.deepl.com/write |
| DeepSeek | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://www.deepseek.com/ |
| DeepSeek Harness | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://download.deepseek.com/desktop/dsh-latest-macos-arm64.dmg；https://download.deepseek.com/desktop/dsh-latest-windows-x64.exe（核验：2026-12-24） |
| Elicit | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://elicit.com/ |
| Gamma | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://gamma.app/ |
| Gemini | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://gemini.google.com/ |
| Gemini CLI | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://github.com/google-gemini/gemini-cli（核验：2026-12-24） |
| Genspark | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://www.genspark.ai/ |
| GitHub Copilot | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://github.com/copilot |
| Google AI Studio | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://aistudio.google.com/ |
| Grok | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://grok.com/ |
| Ideogram | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://ideogram.ai/ |
| Kimi | 已核验（签名匹配） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | codesign local /Applications/Kimi.app (version verified 2026-12-24)；https://www.kimi.com/（核验：2026-12-24） |
| Kimi Code | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://code.kimi.com/kimi-code/desktop/download/KimiCode-mac-arm64.dmg（核验：2026-12-24） |
| KimiCU | 已核验（签名匹配） | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | codesign local /Applications/KimiCU.app strict verification (2026-12-24)（核验：2026-12-24） |
| Kiro | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://kiro.dev/ |
| Le Chat | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://chat.mistral.ai/ |
| LM Studio | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://lmstudio.ai/（核验：2026-12-24） |
| LobeChat | 不支持自动识别 | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://lobehub.com/（核验：2026-12-24） |
| Lovable | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://lovable.dev/ |
| Manus | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://manus.im/ |
| Microsoft Copilot | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://copilot.microsoft.com/ |
| Midjourney | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://www.midjourney.com/ |
| MiniMax | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://www.minimax.io/ |
| Muse | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 内置规则（v1.3.3 继承） |
| NotebookLM | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://notebooklm.google/ |
| Office 内的 Copilot | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | https://copilot.microsoft.com/ |
| OpenCode | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://opencode.ai/product（核验：2026-12-24） |
| Perplexity | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://www.perplexity.ai/ |
| Poe | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://poe.com/ |
| QoderWork CN | 已核验（签名匹配） | 已核验（签名匹配） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://static.qoder.com.cn/qoder-work-cn/releases/latest/QoderWorkCN-arm64.dmg；https://static.qoder.com.cn/qoder-work-cn/releases/latest/QoderWorkCN-Setup-User-x64.exe（核验：2026-12-24） |
| QuillBot | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://quillbot.com/ |
| Qwen | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://chat.qwen.ai/ |
| Qwen Code | 不支持自动识别 | 不支持自动识别 | 不支持自动识别 | 不可自动确认（仅用户主动补记） | https://github.com/QwenLM/qwen-code（核验：2026-12-24） |
| Runway | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://runwayml.com/ |
| SciSpace | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://scispace.com/ |
| Sora | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://sora.com/ |
| Suno | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://suno.com/ |
| Trae | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://www.trae.ai/ |
| v0 | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://v0.app/ |
| Windsurf | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 不支持自动识别 | 不支持自动识别 | https://windsurf.com/ |
| WorkBuddy | 已核验（签名匹配） | 候选待核验（仅 Pending） | 不支持自动识别 | 不可自动确认（仅用户主动补记） | codesign local /Applications/WorkBuddy.app and user read-only package metadata (2026-12-24)；https://www.workbuddy.cn/（核验：2026-12-24） |
| 千问 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://www.qianwen.com/ |
| 即梦 AI | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://jimeng.jianying.com/ |
| 可灵 AI | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://klingai.com/ |
| 扣子 | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://www.coze.cn/ |
| 文心 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://wenxin.baidu.com/ |
| 智谱清言 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://chatglm.cn/ |
| 海螺 AI | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://hailuoai.com/ |
| 百度文库 AI | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://wenku.baidu.com/ |
| 秘塔 AI 搜索 | 不支持自动识别 | 不支持自动识别 | 已核验（签名匹配） | 不支持自动识别 | https://metaso.cn/ |
| 腾讯元宝 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://yuanbao.tencent.com/ |
| 讯飞星火 | 不支持自动识别 | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://xinghuo.xfyun.cn/ |
| 豆包 | 候选待核验（仅 Pending） | 候选待核验（仅 Pending） | 已核验（签名匹配） | 不支持自动识别 | https://www.doubao.com/ |

## 未验证限制说明

- 标记为“候选待核验（仅 Pending）”的平台规则，尚未固定官方签名 CN/Team ID 或未核实安装包内层可执行文件；这类候选即使在用户电脑上出现，也只产生 `ai.pending` 待核验区间，不会被确认为 AI 使用，也不影响用户对实际使用情况的主动补记。
- Firefox 当前未在测试机安装，未做真实浏览器联测；Safari 扩展自动开启受系统签名与手动开关限制，相关限制在测试记录中如实列出。
