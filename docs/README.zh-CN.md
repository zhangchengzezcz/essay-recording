# essay recording

[English](../README.md) · **简体中文**

**你的作品，你的过程，你的佐证。**<br>
Your work. Your process. Your proof.

继续用 Word、Pages、WPS 或你习惯的编辑器写作。essay recording 把草稿版本、截图和参考资料保存在本机。你可以对比两次修改，找回一份旧稿，或选出愿意分享的内容，生成一份创作过程报告。

**[下载最新版本](https://github.com/zhangchengzezcz/essay-recording/releases/latest)** · [Mac 安装说明](../build/Installer/Guide.txt) · [隐私与存储](#隐私与存储) · [从源码构建](#开发)

## 选择下载文件

| 设备 | 发布附件 | 安装方式 |
| --- | --- | --- |
| Apple 芯片 Mac，macOS Sonoma 14 或更高版本 | `essay-recording-…-macOS-arm64.dmg` | [打开磁盘映像](images/mac-install.png)，将 **essay recording** 拖入「应用程序」，复制完成后推出映像。 |
| Windows 11 x64 | `essay-recording-…-Windows-x64-Setup.exe` | 运行安装程序。可选的浏览器扩展随应用提供。 |

本次为开发版。Mac 应用使用 Apple Development 证书签名，未经 Apple 公证。Windows EXE 没有发布者签名。打开前请核对同一版本的 `SHA256SUMS`。在 Mac 终端中使用 `shasum -a 256`，在 Windows PowerShell 中使用 `Get-FileHash -Algorithm SHA256`，命令后面加下载文件的路径。摘要一致表示文件与发布清单相符。

**更新前请先退出应用并备份项目。** 首次打开旧项目时，本地历史数据库可能升级。关联目录中的原始文档需要单独备份。

## 应用内更新

1.3.1 及更早版本需先手动安装 1.3.2。Mac 请在「应用程序」原位替换同名应用。Windows 请运行 x64 安装程序。

在「个人资料 → 软件更新」中设置。默认开启自动检查，关闭自动下载。应用在启动时和运行中约每 5 分钟向 GitHub 检查更新，返回前台、唤醒或恢复联网时也会按间隔检查。检查失败会延长重试间隔。检查请求不上传项目内容。关闭自动检查后，仍可通过 Mac 应用菜单或 Windows 的 Ctrl+U 手动检查。

发现新版时立即提醒。开启自动下载后，下载并校验完成会再次提示。Mac 使用 Sparkle，可选择重启安装或退出时安装。Windows 经确认后才启动安装程序。

## 首次使用

1. 选择署名和头像，或直接跳过。之后可以点右上角的头像修改。
2. 点击「新建项目」。要跟踪文档，在「工作空间」关联文件夹，选择仅保存索引或保留版本。关联模式下原件留在原处。选择托管模式时，应用会把你选定的文件复制到项目的独立目录。
3. 要保存画面，先选择显示器、所有屏幕或指定窗口，检查实际预览和隐私遮挡，再开始录制。Mac 会在需要时请求屏幕录制权限。只想记录文档变化时，在「工作空间」选择「仅记录文件」，这时不会截图或统计键鼠操作。
4. 更改录制范围前先暂停。写作结束后停止录制，打开「时间线」回看，再从「导出」选择要生成的文件。

## 日常使用

| 位置 | 常用操作 |
| --- | --- |
| 所有项目 | 查找最近或已归档的项目，查看存储用量，导入项目归档。将项目移入「已归档」后，本地数据仍会保留。 |
| 录制 | 间隔可选 30 秒、1 分钟、2 分钟、5 分钟或「自定义」5–3600 秒。智能截图会跳过相似画面，可能遗漏微小变化。重要节点可以点「立即截图」。为截图写备注并选择要导出的画面。 |
| 时间线 | 按类别、会话或关键词查找截图、文档变动、资料和自愿填写的 AI 使用声明。 |
| 工作空间 | 对比已保存的版本，固定重要版本，用新文件名恢复副本。绿色加号表示新增，红色减号表示删除。文本和 DOCX 正文支持内容对比，部分格式和批注可能无法还原。PDF 等复杂文件会尽可能保留快照。 |
| 资料 | 保存 PDF、文档、图片和网页链接，添加笔记、引用、页面批注及版本关联。可以搜索已提取的正文和保存的 OCR 文字。Mac 支持索引 PDF 文字层，Windows 可按页识别，支持的语言取决于系统语言包。 |

## 浅色与深色外观

工作空间跟随系统切换。浅色用纯白底，深色用纯黑底，侧栏和文件详情用中性灰分区。切换外观不会改变已保存的截图、文档和导出文件。

| 工作空间 | 浅色 | 深色 |
| --- | --- | --- |
| macOS | [白色背景](images/mac-workspace.png) | [黑色背景](images/mac-workspace-dark.png) |
| Windows | [白色背景](images/windows-workspace.jpg) | [黑色背景](images/windows-workspace-dark.jpg) |

## 选择分享范围

- **MP4、分镜 PDF 或 PNG** 使用已选截图。分享前请检查标题、时间、备注和活动统计。Windows 将这类导出保存到当前项目目录。
- **创作过程报告 PDF** 同时保存中文和英文两份，学生原文保持原语言。可公开的证据默认包含，省略的内容及缺少的说明理由在报告中标明。可以按工具和时段调整说明、截图、节选与文件版本。私人修订不会替换已选的旧稿。普通录制截图默认全选，识别到的聊天原图及其相同副本需单独确认。旧项目可能没有来源信息，分享前请自行复核。报告区分未选和已删除的画面，提示原截图时间与 AI 工具前台时段的重合。请逐页检查预览，文字替换无法遮挡截图中的内容。报告只反映实际留存的记录，可能存在未记录的时段。AI 使用说明由用户自行填写，报告不提供原创率评分，也不能证明作者从未使用 AI。
- **完整项目归档 ZIP** 包含已保存的历史版本、资料、笔记及所有留存的截图，包括未勾选的画面。ZIP 未加密。仅索引文件的正文、未保存的原件和文件夹访问权限不会随归档转移。导入会新建独立项目，继续记录前请重新关联目录。旧记录中没有时区的时间按导入端本地时区解释。

## 隐私与存储

项目保存在本机。关联目录可在未录制时检查文件变化，重开后能核对上次保存的版本，无法重建关闭期间的每一步。应用仅在可见且已启动的录制会话内记录所选范围的前台 AI 工具活动，[网站识别](../Browser/README.md)需单独授权，仅处理普通窗口的活跃标签，不采集隐私标签、后台标签或网页内容。前台时长不能证明使用了 AI。录制按间隔采集静态画面，开始前请检查目标和遮挡区域。所选排除应用及受保护窗口会被排除或使画面跳过，部分内容可能无法获取。应用不保存原始键鼠事件或输入字符，截图和文档版本仍可能包含私人文字。

| 平台 | 项目数据目录 |
| --- | --- |
| macOS | `~/Library/Application Support/essay recording/WritingProcess` |
| Windows | `%LOCALAPPDATA%\essay recording\writing_process` |

应用在关联目录、重开项目、录制期间及手动刷新时检查变化。重开时发现的新增或修改内容记录实际发现时间。连续保存可能合并。隐藏文件、链接、云占位文件和部分构建目录可能跳过。每个快照最多 64 MiB，每批最多读取 256 MiB。归档最多 10 万个条目，展开后最多 8 GiB，每项上限 64 MiB。请留意时间线中的记录缺口，清理前先检查预览。删除项目前，先移出要保留的托管文档及导出文件。

## 开发

保留 [Mac](../Mac/)、[Windows](../Windows/) 和 [Shared](../Shared/) 三个目录的相对位置。两端使用稳定版 Rust 和锁定的 Cargo 依赖。共享版本库采用 SQLite 事务、JSON 元数据、SHA-256 内容标识、Zstandard 压缩和有深度上限的增量存储。Mac 导入托管文档时优先尝试文件系统克隆，不支持时回退到复制。ZIP 中包含校验清单。本地摘要仅供核对数据完整性。

| 平台 | 构建工具与入口 | 输出位置 |
| --- | --- | --- |
| macOS | SwiftUI 和 AppKit。准备 Xcode 27、Python 3 及已登录的 Finder 桌面会话。用 [EssayRecording.xcodeproj](../EssayRecording.xcodeproj/) 编辑，运行 [build/Build.command](../build/Build.command) 打包当前 Mac 架构的 DMG。 | `build/Output/essay recording.dmg` |
| Windows | Rust 和 Win32，使用原生 C++ 桥接部分截图、媒体与文档接口。准备 x64 MSVC 版 Rust、Visual Studio C++ Build Tools 和含 C++/WinRT 的 Windows SDK，并安装带简体中文语言文件的 Inno Setup 6。在 x64 Native Tools 命令提示符中运行 [Windows/Build.cmd](../Windows/Build.cmd)。 | `Windows\dist\essay-recording-…-Windows-x64-Setup.exe` |

运行 `cargo test --manifest-path Shared/Cargo.toml --release --locked` 检查版本库和归档。Mac 的 [Test.command](../build/Scripts/Test.command) 编译 14、15、26、27 四个部署目标，在当前系统上执行导出和导航测试。完成后再运行打包脚本。Windows 构建脚本包含原生窗口和导出测试。[跨端往返测试](Testing.md) 需要两套系统。

图标分层文件位于 [EssayRecording.icon](../Mac/Resources/EssayRecording.icon/)，另附[图层与彩蛋编辑说明](../build/IconTools/使用说明.txt)。

## 许可

essay recording 采用 [MIT 许可](../LICENSE)。
