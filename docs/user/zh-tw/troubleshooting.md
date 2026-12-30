---
title: 檔案安全與疑難排解
description: 救回修改、找回舊版本，以及解決常見問題。
---

## 當機後救回修改

如果 rmdv 意外關閉或突然斷電，你的修改還在。再打開那個檔案時，會出現一列讓你選 **Restore Edits** 或 **Discard**。就算選擇捨棄，本機歷史裡還是會留一份。

存檔不會只寫到一半。磁碟上的檔案要嘛是舊版本，要嘛是新版本。

## 找回舊版本

rmdv 覆蓋檔案之前會先留一份，每個檔案最多 50 份。打開檔案，按 <kbd>⌘⇧P</kbd>，執行 **Show Local History of This File**，就會在 Finder 或檔案管理員裡顯示最新的一份，其他舊版本也在旁邊。

本機歷史只有從 rmdv 裡蓋掉的版本，不能當作備份。

## 什麼會離開你的電腦

你的檔案不會。rmdv 只有檢查更新，以及載入文件裡引用的網路圖片時會用到網路。[離線模式](cli.md#offline-mode)會把兩者都關掉。

## rmdv 把檔案放在哪裡

rmdv 不會在你的資料夾裡放東西，除了你自己加進筆記的檔案。

| | 設定和主題 | 歷史、草稿和修改標記 |
|---|---|---|
| macOS | `~/Library/Application Support/rmdv` | `~/Library/Application Support/rmdv` |
| Linux | `~/.config/rmdv` | `~/.local/share/rmdv` |
| Windows | `%APPDATA%\rmdv` | `%LOCALAPPDATA%\rmdv` |

## 常見問題

### 清單裡找不到某個檔案

- rmdv 列出的是文件，不包括程式碼、記錄檔和圖片。[支援的檔案](formats.md)說明列出哪些，以及其他檔案怎麼打開。
- 名稱以句點開頭的檔案和資料夾會隱藏，按 <kbd>⌘⇧.</kbd> 顯示。
- 資料夾非常大時，rmdv 最多列 5,000 個檔案，<kbd>⌘P</kbd> 則往下找 8 層。請改開裡面比較小的資料夾。

### 沒辦法在檔案裡打字

PDF、CSV、HTML、程式碼和圖片只能讀。JSON、YAML、TOML、TeX 和純文字請用原始碼檢視（<kbd>⌘⇧E</kbd>）。

### PDF 是空白的

它很可能是掃描檔，裡面沒有文字。如果 Windows 上的 rmdv 說需要 `pdfium.dll`，請改用[安裝檔](install.md#windows)，不要用單獨的 `rmdv.exe`。

### 終端機找不到 rmdv

從指令面板執行 **Install CLI**。在 Linux 上，確認 `~/.local/bin` 在你的 `PATH` 裡。

### Windows 對安裝檔跳出警告

安裝檔還沒有程式碼簽章。在 SmartScreen 視窗選**其他資訊**，再選**仍要執行**。每個版本的 `SHA256SUMS` 都有檢查碼，你可以先核對下載的檔案。

### 沒有出現修改標記

第一次打開資料夾時，裡面的內容全部當作讀過。另外也確認設定裡的 **Mark what changed** 有打開。

## 回報問題

到 [GitHub 開一個 issue](https://github.com/minchenlee/rmdv/issues)，寫下你做了什麼、用什麼系統，以及 rmdv 的版本。如果 rmdv 當掉了，附上歷史和草稿資料夾裡的 `crash.log` 會很有幫助。裡面可能有你電腦上的檔名，附上之前請先看過。
