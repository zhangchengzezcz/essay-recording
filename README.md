# essay recording

**English** · [简体中文](docs/README.zh-CN.md)

**Your work. Your process. Your proof.**<br>
你的作品，你的过程，你的佐证。

Keep writing in Word, Pages, WPS or your usual editor. essay recording saves a local history of your drafts, screenshots and sources. Compare two versions, recover a copy or share the parts of your process you choose.

**[Download the latest release](https://github.com/zhangchengzezcz/essay-recording/releases/latest)** · [Mac installation guide](build/Installer/Guide.txt) · [Privacy and storage](#privacy-and-storage) · [Build from source](#development)

## What's new in 1.3.6

Latest release: [essay recording 1.3.6](https://github.com/zhangchengzezcz/essay-recording/releases/tag/v1.3.6) · [All releases](https://github.com/zhangchengzezcz/essay-recording/releases)

- **Browsers are now recorded on screen:** browsers (Safari, Chrome, Edge, Firefox and other browsers) are no longer filtered out of screenshots or the window picker. Display capture, specific-window capture and foreground app activity all record browsers normally. Password managers and system credential prompts remain protected and are still skipped.
- **Anti-bypass browser gate stays on:** every installed browser (Chrome, Edge, Firefox, Safari) must have its extension enabled, connected to the native helper and granted all catalogued AI sites before recording starts or resumes. The extension adds catalogued AI site detection on top of screen capture; one-click catalog grant can be done at any time and persists until revoked.
- **Windows extension setup & gate brought to parity with Mac:** Windows now has an in-app Browser Extension setup dialog with per-browser detection and one-click native helper registration (Chrome, Edge and Firefox, each with its own unpacked folder including a dedicated `edge` folder), step-by-step instructions, anti-bypass Continue and Start/Resume gates, and per-browser heartbeats. Native helper registration on Windows no longer writes `\\?\` verbatim paths that Chrome cannot launch.
- **Windows permission page and agreement fixes:** removed the misleading "System settings" button on Screen Capture (Windows screenshots use built-in GDI capture and do not go through Windows Graphics Capture settings), and fixed wrapped agreement text (especially the third Background Information Collection Agreement) being truncated with `...` ellipses and cramped line spacing.
- **In-app update notes:** the signed Mac Sparkle feed (`appcast.xml`) and Windows feed (`windows-update.json`) carry 1.3.6 release notes, which appear directly in the app's Software Update dialog and Profile → Software Update page.

## Choose your download

| Computer | Release asset | Getting started |
| --- | --- | --- |
| Apple silicon Mac, macOS 14 Sonoma or later | `essay-recording-…-macOS-arm64.dmg` | Open the downloaded disk image, drag **essay recording** into **Applications**, then eject it. |
| Windows 11, x64 | `essay-recording-…-Windows-x64-Setup.exe` | Run the installer. The optional browser integration is included. |

These are development builds. The Mac app is signed with an Apple Development certificate and has not been notarized by Apple. The Windows executable has no publisher signature. Check the file against `SHA256SUMS` in the same release before opening it. Use `shasum -a 256` on macOS or `Get-FileHash -Algorithm SHA256` in PowerShell with the downloaded file path. A matching digest checks the download against that release.

**Before upgrading**, quit the app and back up your projects. Keep any linked documents separately. Opening a project may upgrade its local history database.

## Updates

Install 1.3.2 manually if you have 1.3.1 or earlier. Replace **essay recording.app** in Applications or run the Windows x64 installer.

**Profile → Software Update** controls checks and downloads. Checks run at launch and about every five minutes while open. Returning to the app, waking or reconnecting can trigger an earlier check. Failures slow down retries. No project material is sent to GitHub. Checks can be disabled. Use the Mac app menu or Ctrl+U on Windows for a manual check.

The app alerts you when it finds a new release. Automatic downloads are off by default. A second prompt appears after verification. Sparkle on Mac supports restarting now or installing on quit. On Windows, confirm before the installer opens.

## First launch

1. Read and separately accept the three agreements (Terms of Use, Privacy Policy, Background Information Collection Agreement). Existing users upgrading from an older version re-confirm updated agreements once. Declining keeps a restricted page that still lets you export or manage existing local data. Choose a display name and picture, or skip. Both macOS and Windows follow the system language by default and support switching between English and Simplified Chinese; changing language or agreement layout never re-asks for unchanged personal settings or deletes data.
2. Create a project with **新建项目**. To track documents, open **工作空间** and link a folder. Choose indexing only or save versions. A linked folder stays in place. Managed mode lets you copy selected documents into a separate project folder.
3. For screenshots, choose a display, all displays or a window. Review the capture preview and privacy settings before you start. On Mac, grant screen recording access when prompted. For a session without screenshots or activity counters, use **仅记录文件** in Workspace.
4. Pause before changing the capture target. Stop when finished, then open **时间线** to review what was saved. Use **导出** to choose an output.

## Everyday use

| Area | What you can do |
| --- | --- |
| Projects | Search recent and archived projects, check storage, import an archive or resume a project. Archiving a project keeps its data on disk. |
| Capture | Choose 30 seconds, 1, 2 or 5 minutes, or **自定义** for 5–3600 seconds. Smart capture skips similar frames and can miss subtle edits. Use **立即截图** for a milestone. Add notes and choose which frames to export. |
| Timeline | Search events, filter by session or category, and revisit screenshots, file changes, sources and voluntary AI disclosures. |
| Workspace | Compare saved versions, pin important ones and restore under a new filename. Inline edits highlight new text in green and show removed text in red with a strikethrough. Text and DOCX body comparisons omit some formatting. PDFs and other complex formats retain snapshots where possible. |
| Research | Save PDFs, documents, images and web links. Add notes, citations, page annotations and links to draft versions. Search extracted text and saved OCR. Mac can index a PDF text layer. Windows uses on-demand page OCR and installed recognition languages. |

## Light and dark appearance

The workspace follows the system appearance. macOS uses system semantic window backgrounds with slightly lighter content surfaces; Windows follows system light/dark colors with native control styling. Neutral gray separates navigation and file details. Changing appearance leaves saved screenshots, documents and exports unchanged.

## Choose what to share

- **MP4, PDF storyboard or PNG** uses included screenshots. Review titles, notes, timestamps and activity summaries before sharing. Windows saves these exports inside the project folder.
- **Project report** saves Chinese and English PDFs together. Your own writing stays in its original language. Ordinary project screenshots start selected, including frames excluded from video. Choose notes, intervals, excerpts and chat pictures by visit. Saving a private revision keeps the earlier selection. Identified originals of chat attachments and their exact duplicates require separate confirmation, even with Select All. Review older projects manually because previous versions did not track every attachment’s origin. Check the preview and remove sensitive images before sharing. Eligible evidence is included by default; omissions and missing reasons are shown in the report. Reports distinguish omitted screenshots from deletions and flag timing overlaps without inferring what a deleted image showed. Text replacements cannot hide pixels in a screenshot. A report describes the records that were kept. Gaps are possible, AI disclosures are self-reported and the app does not assign an originality score.
- **Project ZIP** is an unencrypted backup of saved records, including excluded screenshots, notes and sources. Index-only content, unsaved originals and folder permissions are outside the archive. Import creates a separate project. Relink your folder to resume tracking. Older timestamps without a time zone use the importing computer’s local time.

## Privacy and storage

Projects stay on your computer. Linked workspaces can track edits even when capture is off and reconcile files when the app reopens. The app cannot reconstruct intermediate edits made while it was closed.

During a visibly active recording session, the app tracks foreground AI-tool activity within the selected scope. [Browser setup](Browser/README.md) requires separate permission and supports one-click catalog grant at any time (browser grants stay until you revoke them; per-site control is under Advanced settings). On macOS, every installed browser must have its extension enabled, connected and fully granted before recording can start or resume. The extension considers only the active regular tab; private tabs, background tabs and page contents are not collected by the extension. Foreground time does not establish that someone used AI. Desktop AI tools use three-state code-signature verification: verified signature plus matching official Team ID (Mac) or certificate subject CN (Windows) confirms identity; known candidates with missing, unconfigured or mismatched signatures are recorded only as pending intervals, never as confirmed AI use. Management wrappers (CC Switch, Cockpit Tools), generic shells and CLI runtimes are never treated as AI evidence; CLI tools can only be added by an explicit manual note. Reports include a recording timeline, gap start/end intervals, durations (marking unknown durations explicitly), and `cause undetermined` labels where applicable, with saved per-gap reasons or an explicit missing-reason marker. See [AI tool catalog](docs/ToolCatalog.md). Chat text and pictures are added manually.

Capture takes periodic still images. Check the selected target and mask before recording confidential material. The recording controls allow exclusions and masks. Browsers are included in screenshots and window capture; password managers and system credential prompts are excluded or cause frames to be skipped. The app does not log keystrokes or raw mouse events. Screenshots and document versions can still contain private text.

| Platform | Local project data |
| --- | --- |
| macOS | `~/Library/Application Support/essay recording/WritingProcess` |
| Windows | `%LOCALAPPDATA%\essay recording\writing_process` |

Folder checks run on connection, on reopening the project, during sessions and when you refresh. New and changed content found on reopening is recorded at discovery time. Quick saves may be combined. Hidden files, links, cloud placeholders and some build directories may be skipped. A snapshot is limited to 64 MiB per file and a scan reads up to 256 MiB per batch. Archive limits are 100,000 entries and 8 GiB expanded, with a 64 MiB per-entry limit. Review history gaps and the cleanup preview. Move managed documents and exported files you want to keep before deleting a project.

## Development

Keep [Mac](Mac/), [Windows](Windows/), [Browser](Browser/), [build](build/) and [Shared](Shared/) together. Both builds use stable Rust and locked Cargo dependencies. The shared library uses SQLite transactions, JSON metadata, SHA-256 content identifiers, Zstandard and bounded deltas. On Mac, managed imports try a filesystem clone before copying. ZIP archives include a checksum manifest. Local checksums cannot establish authorship or whether AI was used.

| Platform | Toolchain and entry point | Output |
| --- | --- | --- |
| macOS | SwiftUI and AppKit. Use Xcode 27, Python 3 and a logged-in Finder session. Open [EssayRecording.xcodeproj](EssayRecording.xcodeproj/) to edit or run [build/Build.command](build/Build.command) to package for the host architecture. | `build/Output/essay recording.dmg` |
| Windows | Rust and Win32 with native C++ bridges for capture and media. PDF previews use Hayro and OCR uses Windows APIs. Use the x64 MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK and Inno Setup 6 with the Simplified Chinese translation. Run [Windows/Build.cmd](Windows/Build.cmd) from an x64 Native Tools prompt. | `Windows\dist\essay-recording-…-Windows-x64-Setup.exe` |

Run `cargo test --manifest-path Shared/Cargo.toml --release --locked` for history and archive tests. On Mac, [Test.command](build/Scripts/Test.command) compiles deployment targets 14, 15, 26 and 27, then runs export and navigation tests on the host. Run the packaging command separately. Windows builds run the native dialog and export tests. [Cross-platform exchange](docs/Testing.md) requires both systems.

The layered app icon is in [EssayRecording.icon](Mac/Resources/EssayRecording.icon/). See [icon editing notes](build/IconTools/使用说明.txt).

## License

essay recording is available under the [MIT License](LICENSE).
