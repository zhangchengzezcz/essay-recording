# essay recording

essay recording 是一款适用于 macOS 和 Windows 的写作过程记录工具。写论文时，它会按设定的间隔截取所选屏幕。写完后，你可以挑选画面、添加备注，再导出为延时视频（MP4）或分镜页（PDF、PNG）。

截图和键鼠操作统计保存在本机。你也可以选择统计前台应用的使用时长。截图会包含整个显示器的内容，分享前请检查画面中的个人信息。

## 从源码构建

- **macOS** 使用 Xcode 26 或更高版本，在项目根目录运行 `./build-mac.command`。首次录制时，按系统提示授予屏幕录制权限。
- **Windows** 安装 Rust（x64 MSVC）、Visual Studio 2022 C++ Build Tools 和 Windows SDK，在 x64 Native Tools 命令提示符中运行 `build-windows.cmd`。

构建完成后，在 `dist` 目录打开对应平台的应用。
