---
title: 匯出 HTML
description: 把一篇筆記變成一個到哪都能打開的 HTML 檔。
---

rmdv 會把一篇筆記寫成一個 HTML 檔，樣式、你電腦上的圖片，以及畫好的圖表和數學式全部包在裡面。頁面裡沒有腳本，任何瀏覽器都能打開。

## 從 app 匯出

打開筆記，按 <kbd>⌘⇧P</kbd>，執行 **Export as HTML**。檔案會存在筆記旁邊，外觀就是你畫面上的主題。

## 從指令列匯出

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

rmdv 不會直接輸出 PDF。先匯出 HTML，用瀏覽器打開，再列印成 PDF。
