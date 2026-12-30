---
title: 安裝
description: 在 macOS、Windows、Linux 上安裝、更新和移除 rmdv。
---

rmdv 就是一個程式，不用註冊，也不用設定。照你的系統看下面其中一段就好。

## macOS

到 [Releases](https://github.com/minchenlee/rmdv/releases/latest) 下載適合你的 Mac 的磁碟映像檔，把 rmdv 拖到「應用程式」：

- Apple 晶片：`rmdv_*_aarch64.dmg`
- Intel：`rmdv_*_x86_64.dmg`

App 已經簽署並通過 Apple 公證。

想從終端機安裝，就用這個腳本。它會一併裝好 `rmdv` 指令。

```sh
curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh
```

腳本會把最新版裝在你自己的帳號底下，不需要 `sudo`。取代任何檔案之前，會先核對下載內容和該版本公布的檢查碼。你也可以先[看過腳本內容](https://github.com/minchenlee/rmdv/blob/main/scripts/install.sh)。

## Windows

到 [Releases](https://github.com/minchenlee/rmdv/releases/latest) 下載其中一個：

- `rmdv_*_x64-setup.exe`：安裝檔。
- `rmdv.exe`：免安裝，直接執行。

這兩個檔案沒有程式碼簽章，SmartScreen 可能會請你確認。要讀 PDF 請用安裝檔，它會一起裝好 `pdfium.dll`；單獨的 `rmdv.exe` 沒有附這個檔案。

## Linux

支援 x86-64，需要 Ubuntu 22.04 以上，或年代差不多的系統。macOS 那一段的腳本在這裡也能用，還會把 rmdv 加進應用程式選單。

```sh
curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh
```

想自己來的話，下載 `rmdv-*-x86_64.AppImage`，設成可執行再打開：

```sh
chmod +x rmdv-*-x86_64.AppImage
./rmdv-*-x86_64.AppImage
```

## rmdv 指令

用腳本安裝的話，`rmdv` 指令已經裝好了。如果你在 macOS 或 Linux 上是自己下載安裝，先打開 app，按 <kbd>⌘⇧P</kbd>，執行 **Install CLI**。指令會放在 macOS 的 `/usr/local/bin/rmdv`，或 Linux 的 `~/.local/bin/rmdv`。

如果終端機找不到 `rmdv`，把那個資料夾加進 `PATH`。[指令列與 AI agent](cli.md)列出這個指令能做的事。

## 從原始碼建置

需要 Rust 1.95 以上。

```sh
git clone https://github.com/minchenlee/rmdv && cd rmdv
cargo build --release
./target/release/rmdv path/to/file.md
```

編譯時會下載讀 PDF 用的 PDFium 函式庫。不需要的話，加上 `--no-default-features`。

## 更新

rmdv 啟動時會檢查新版本，之後每六小時檢查一次。想馬上檢查，就從指令面板（<kbd>⌘⇧P</kbd>）執行 **Check for Updates**。

在 macOS 和 Linux 上，rmdv 會下載更新、核對內容，問過你才安裝。在 Windows 上，它會告訴你有新版本，並附上安裝檔的連結。用腳本安裝的人，再跑一次腳本也能更新。

每個版本帶來什麼，看[更新內容](https://rmdv.mclee.dev/zh-tw/changelog/)。

[離線模式](cli.md#offline-mode)開著的時候，rmdv 不會檢查更新。

## 移除

用腳本安裝的話，加上 `--uninstall` 再跑一次：

```sh
curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh -s -- --uninstall
```

其他情況直接刪掉 app。Windows 請從系統設定解除安裝。不管哪一種，你的筆記和 rmdv 的設定都會留著。如果想連設定一起刪掉，[rmdv 把檔案放在哪裡](troubleshooting.md#where-rmdv-keeps-its-files)有列出資料夾。
