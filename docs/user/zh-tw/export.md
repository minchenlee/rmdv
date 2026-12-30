---
title: 匯出與列印
description: 把一篇筆記變成一個 HTML 檔或 PDF，或是印出來。
---

rmdv 會把一篇筆記寫成一個 HTML 檔，樣式、你電腦上的圖片，以及畫好的圖表和數學式全部包在裡面。頁面裡沒有腳本，任何瀏覽器都能打開。

## 從 app 匯出 HTML

打開筆記，按 <kbd>⌘⇧P</kbd>，執行 **Export as HTML**。檔案會存在筆記旁邊，外觀就是你畫面上的主題。

## 從指令列匯出 HTML

```sh
rmdv export notes.md
```

這會在筆記旁邊寫出 `notes.html`，不需要先打開 rmdv。

| 選項 | 作用 |
|---|---|
| `-o page.html` | 寫到指定的檔案；`-o -` 直接輸出到終端機 |
| `--title "My page"` | 設定網頁標題，預設是第一個標題 |
| `--theme nord` | 使用指定的主題；用 `rmdv theme list` 查名稱 |
| `--theme auto` | 跟著讀者的淺色或深色設定 |
| `--offline` | 把網路圖片換成連結，頁面就不會載入任何外部內容 |

沒有加 `--theme` 時，頁面會和你的 rmdv 一樣：同樣的主題、字級、行距和內文寬度。

要匯出其他程式產生的 Markdown，用管線接過來：

```sh
cat notes.md | rmdv export - > notes.html
```

## 做成 PDF

按 <kbd>⌘⇧P</kbd>，執行 **Export as PDF**。PDF 會存在筆記旁邊，有頁碼，標題也會變成書籤。從指令列匯出：

```sh
rmdv export notes.md --pdf
```

| 選項 | 作用 |
|---|---|
| `-o report.pdf` | 寫到指定的檔案 |
| `--paper letter` | 使用 Letter 紙張，也可以用 `a4`；預設是你所在地區常用的尺寸 |

轉成 PDF 的是你電腦上的瀏覽器：Chrome、Edge、Brave 或 Chromium，有哪個就用哪個，不會跳出視窗。都沒有的話，rmdv 會打開預設瀏覽器的列印視窗，讓你選 **另存為 PDF**；指令列則會停下來顯示錯誤。如果瀏覽器裝在特別的位置，把 `RMDV_BROWSER` 設成它的程式檔。

PDF 一律是白底淺色。如果你用深色主題，會改用你的淺色主題的配色。摺疊的部分會展開印出，連到其他筆記的連結會變成一般文字。

rmdv 不會蓋掉不是它做的 PDF。app 會換一個檔名，例如 `notes (2).pdf`。

## 列印

按 <kbd>⌘⇧P</kbd>，執行 **Print…**。預設瀏覽器會打開筆記和列印視窗，版面和 PDF 一樣。在 Mac 上，File 選單裡也有 **Print…**。
