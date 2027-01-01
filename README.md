<div align="center">

<img src="docs/icon.png" width="128" alt="Feather icon">

# Feather

### The lightweight browser

A small, fast, **open source** browser for Windows. The whole program is about **1 MB**.

[![Download](https://img.shields.io/badge/Download-Feather%20Setup-2b2b2e?style=for-the-badge&logo=windows11&logoColor=white)](https://github.com/akithebastard/feather/releases/latest/download/Feather-Setup.exe)
[![Version](https://img.shields.io/github/v/release/akithebastard/feather?style=for-the-badge&label=Version&color=2b2b2e)](https://github.com/akithebastard/feather/releases/latest)
[![Open source](https://img.shields.io/badge/Open%20source-MIT-2b2b2e?style=for-the-badge)](LICENSE)

<img src="docs/home.png" width="860" alt="A new tab in Feather">

</div>

## Why it is light

Most browsers bring a whole web engine with them. Feather uses the one that is already part of Windows (Microsoft Edge WebView2), so websites work as they do in Edge, and Feather adds only its own small window around it.

- The start page needs **under 2 MB of memory**. The engine starts when you open a website.
- Tabs you are not using go to sleep and come back where you left them.
- Drag a tab out to give it its own window, on a second screen for example. Videos keep playing.
- Nothing runs in the background after you close it.

## What it does

| | |
|---|---|
| **No ads** | uBlock Origin Lite and SponsorBlock install by themselves and stay up to date. BTRoblox is there too, if you want it. |
| **Yours** | Themes, accent colours, brightness, fonts, or your own picture, with colours that match it by themselves. |
| **Calm Google** | If you like, Google shows only links: no AI answers, no shopping boxes. |
| **Light YouTube** | An optional simpler YouTube that needs about a third less memory. |
| **Downloads** | Progress, speed and time left under one button. A download that was cut off goes on by itself. |
| **Passwords** | Saved and filled in for you, locked to your Windows account. |
| **Moving in** | Brings history and bookmarks from Firefox, Chrome, Edge and Brave, and passwords from a file. |
| **And the rest** | Private windows, pinned tabs, picture in picture, zoom that is remembered per website, backups, updates. |

<div align="center">

### Your colours

Pick a theme, an accent colour and how bright it should be. Everything changes as you click.

<img src="docs/themes.webp" width="760" alt="Changing themes in the first start">

### Downloads that do not give up

Internet gone in the middle of a download? Feather waits, tries again by itself,<br>and goes on where it stopped instead of starting over.

<img src="docs/downloads.webp" width="620" alt="A download is cut off, goes on by itself and finishes">

</div>

## Install

1. Download **[Feather-Setup.exe](https://github.com/akithebastard/feather/releases/latest/download/Feather-Setup.exe)** and open it.
2. Press **Install**. It checks your PC, and gets WebView2 from Microsoft if it is missing.
3. Feather says hello and walks you through the rest.

<div align="center"><img src="docs/setup.png" width="620" alt="The installer"></div>

Needs Windows 10 (version 1809 or newer) or Windows 11, 64-bit. No administrator rights. To remove it, use *Installed apps* in Windows; it asks whether your bookmarks and passwords should stay.

> **Windows may warn you** that the publisher is unknown, because the program is not signed (a certificate costs money every year). *More info*, then *Run anyway*. The checksum of every file is on the [release page](https://github.com/akithebastard/feather/releases/latest).

## Open source

All of Feather is here, the browser and the installer, under the [MIT licence](LICENSE). Fix bugs, add features, reuse the code, or release your own version. You do not have to ask.

- **Found a bug or have an idea?** Open an [issue](https://github.com/akithebastard/feather/issues) or send a pull request.
- **Want to change something?** You need [Rust](https://rustup.rs) with the `stable-x86_64-pc-windows-gnu` toolchain:

  ```
  cargo build --release
  copy res\WebView2Loader.dll target\release\
  cd setup
  cargo build --release
  ```

  The installer contains the finished browser, so that one comes first.
- **Releasing your own version?** Put your repository into `OWN` in `src/addons.rs`, because that is where Feather looks for updates. Every release needs a `Feather.exe`, a tag like `v1.0.1`, and a line in `res/news.txt`, which people see after the update.

<sub>Feather is not connected to Microsoft, Google, YouTube or Roblox. uBlock Origin Lite, SponsorBlock and BTRoblox belong to their makers and are downloaded from them. WebView2Loader.dll is © Microsoft, see [res/WebView2-LICENSE.txt](res/WebView2-LICENSE.txt).</sub>
