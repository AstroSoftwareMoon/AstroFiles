<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**一款免费、快速、简约的 Windows 10 / 11 文件资源管理器，使用 Rust 编写。**

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Italiano](README.it.md) · [Русский](README.ru.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **简体中文**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

外观和操作与您熟悉的资源管理器一致，并补上了缺少的功能：双窗格、真正的搜索、批量重命名、磁盘占用、重复文件查找和撤消。只有一个小程序，没有广告、账户和遥测。

## 功能

- **标签页和双窗格。** 重新打开程序时恢复标签页。`Ctrl+D` 并排显示两个文件夹。
- **快速。** 多线程读取和排序文件夹，列表只绘制可见部分。
- **快速查看。** 按`空格`放大显示文件，可缩放，用方向键切换到下一个。
- **直达任意位置。** `Ctrl+P` 加上名称的一部分，即可跳转到文件或文件夹。
- **预览。** 无需打开即可查看图片、文本、彩色代码和 ZIP / 7z 内容。
- **强大的搜索。** `发票 ext:pdf size:>1mb modified:<30d` 搜索所有子文件夹，`content:` 搜索文件内容。
- **撤消。** `Ctrl+Z` 可撤消复制、移动、重命名、新建，以及删除到回收站的操作。
- **比较和同步文件夹。** 显示两个文件夹的差异，并按您的选择双向复制。
- **ZIP、7z 等。** 压缩为 ZIP 或 7z，可设置密码。还能解压 TAR、GZ、BZ2 和 XZ。
- **批量重命名。** 支持模板、查找和替换，确认前即可看到结果。
- **磁盘占用。** 用图形展示是什么占满了驱动器。
- **重复文件。** 按内容查找相同的文件，并始终保留一份。
- **颜色标签、文件夹大小、校验和与图片转换，**右键即可使用。
- **融入 Windows。** 可将文件拖到其他程序，用 `Shift+F10` 打开完整的 Windows 菜单，并从回收站还原。
- **键盘优先。** `Ctrl+K` 可按名称找到任何命令。
- **浅色和深色。** 跟随 Windows，或自选主题和强调色。
- **十种语言。** 以您的 Windows 语言启动。

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](quick-look.webp) | ![](compare.webp) |
| ![](batch-rename.webp) | ![](list.webp) |

## 下载

从[发布页面](https://github.com/AstroSoftwareMoon/AstroFiles/releases)获取 `AstroFiles-Setup.exe` 并打开，一键安装，无需管理员权限。不想安装的话，直接运行 `AstroFiles.exe` 即可。需要 64 位 Windows 10 或 11。

> [!NOTE]
> 本程序没有使用付费证书签名，首次运行时 Windows 可能会显示 SmartScreen 警告。

## 构建

需要 [Rust](https://rustup.rs) 1.93 或更高版本：

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## 参与

欢迎提出想法、报告问题和提交修改。翻译由机器完成，母语者的修正会很有帮助：每种语言是 [`locales/`](../locales) 中的一个文件。详情见[英文 README](../README.md)。

## 许可证

[MIT](../LICENSE)
