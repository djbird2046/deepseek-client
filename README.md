# DeepSeek Client

[简体中文](README-zh_CN.md) · [Download DeepSeek Client](https://github.com/djbird2046/deepseek-client/releases/latest)

> Related project · [ChatGPT Client](https://github.com/djbird2046/chatgpt-client) · [Download ChatGPT Client](https://github.com/djbird2046/chatgpt-client/releases/latest)

I prefer using DeepSeek Chat in a dedicated desktop window, so I built this lightweight wrapper for `chat.deepseek.com`. DeepSeek handles sign-in, and the system webview manages the session.

Thanks to the Vitul team for making this app easy to build. I highly recommend their toolkit. [Vitul](https://github.com/agentos-org/vitul)

DeepSeek Client is an unofficial desktop client for DeepSeek Chat. It uses Vitul and the system webview to open the chat website in a native window. Sign in with your DeepSeek account. [DeepSeek Chat](https://chat.deepseek.com/)

![DeepSeek Client chat interface on macOS](docs/screenshots/deepseek.png)

## Build on macOS

The current build has been tested on Apple silicon running macOS 27.2.1. To build it, install Node.js with npm, Rust, and Xcode Command Line Tools.

```sh
npm ci
npm run build
open "src-vitul/target/release/bundle/macos/DeepSeek Client.app"
```

Run `npm run dev` to launch the development build. The project pins `@litevar/vitul` to `0.5.9`. Window and bundle settings are in `vitul.conf.json`. The `.app` is ad hoc signed for local use.

## Page controls on macOS

The native **Page** menu is available in English, Simplified Chinese, and Traditional Chinese. In new windows opened inside the app, and on sign-in and standalone pages, the **⋯** button in the upper-right corner opens the same menu with icons for each action.

| Action | Shortcut |
| --- | --- |
| Home (DeepSeek Chat homepage) | `⌘⇧H` |
| Back | `⌘[` |
| Forward | `⌘]` |
| Reload | `⌘R` |

Drag the title bar to move the window. It follows the page's light and dark themes and dims when a dialog opens. On macOS 26 and later, the webpage extends under the title bar, which matches the sidebar and main content backgrounds. Earlier versions use a native title bar that follows the page colors. [Apple WebKit documentation](https://developer.apple.com/documentation/webkit/wkwebview/obscuredcontentinsets)

The title bar shows a loading indicator during page navigation. Site navigation and supported sign-in redirects stay in the app. External links open in the default browser.

The app keeps your sign-in session in WebKit. macOS may ask for microphone access when you start a voice feature on the website.

## License and icon

The source code is available under the MIT License. [License](LICENSE)

The app uses the DeepSeek whale icon from the official website. [DeepSeek icon](https://www.deepseek.com/favicon.ico)
