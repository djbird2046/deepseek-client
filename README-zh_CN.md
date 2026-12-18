# DeepSeek Client

[English](README.md) · [下载 DeepSeek Client](https://github.com/djbird2046/deepseek-client/releases/latest)

> 关联项目 · [ChatGPT Client](https://github.com/djbird2046/chatgpt-client) · [下载 ChatGPT Client](https://github.com/djbird2046/chatgpt-client/releases/latest)

`DeepSeek` 官方一直没有出官方的桌面客户端，但由于作者个人习惯于单独桌面客户端使用，所以特意封装了一个套壳客户端，纯套壳不保存用户信息，可安全使用。

特别感谢 [Vitul](https://github.com/agentos-org/vitul) 用于本次封装，简单易用，强烈推荐。

DeepSeek Client 是一款非官方的 DeepSeek 桌面客户端，通过 Vitul 和系统 WebView 在原生窗口中打开网页版。使用 DeepSeek 账号登录即可。 [DeepSeek 网页版](https://chat.deepseek.com/)

![DeepSeek Client 在 macOS 上的聊天界面](docs/screenshots/deepseek.png)

## 在 macOS 上构建

当前构建已在运行 macOS 27.2.1 的 Apple 芯片 Mac 上测试。构建需要安装 Node.js（含 npm）、Rust 和 Xcode Command Line Tools。

```sh
npm ci
npm run build
open "src-vitul/target/release/bundle/macos/DeepSeek Client.app"
```

运行 `npm run dev` 可启动开发版本。项目锁定 `@litevar/vitul` `0.5.9`，窗口和打包设置位于 `vitul.conf.json`。生成的 `.app` 使用供本机运行的 ad hoc 签名。

## macOS 页面操作

原生「页面」菜单支持简体中文、繁体中文和英文。在应用内打开的新窗口、登录页和独立页面，点击右上角的「⋯」即可打开同一菜单，各项操作都带有图标。

| 操作 | 快捷键 |
| --- | --- |
| 主页（DeepSeek 聊天首页） | `⌘⇧H` |
| 上一页 | `⌘[` |
| 下一页 | `⌘]` |
| 刷新 | `⌘R` |

拖动顶栏即可移动窗口。顶栏跟随网页的浅色和深色主题，弹窗打开时一起变暗。macOS 26 起，网页延伸到顶栏下方，顶栏接续侧栏和正文各自的背景。更早的版本使用随网页配色的原生标题栏。 [Apple WebKit 文档](https://developer.apple.com/documentation/webkit/wkwebview/obscuredcontentinsets)

页面跳转时，顶栏会显示加载提示。站内导航和受支持的登录跳转在应用内完成，外站链接由默认浏览器打开。

登录状态保存在应用的 WebKit 会话中。使用网站的语音功能时，macOS 可能会请求麦克风权限。

## 许可证与图标

源码采用 MIT 许可证。 [许可证](LICENSE)

应用使用来自 DeepSeek 官网的鲸鱼图标。 [DeepSeek 图标](https://www.deepseek.com/favicon.ico)
