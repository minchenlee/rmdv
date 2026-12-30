---
title: 支援的檔案
description: 其他 app 的 Markdown、圖表、數學式、資料檔、PDF、網頁、程式碼、圖片和舊式文字編碼。
---

| 檔案 | 打開的方式 |
|---|---|
| `.md`、`.markdown`、`.mdx` | 可以編輯的文件 |
| `.json`、`.yaml`、`.yml`、`.toml` | 程式碼，或攤開成[心智圖](mindmap.md#json-yaml-and-toml)；在原始碼檢視裡編輯 |
| `.tex` | 文件；在原始碼檢視裡編輯 |
| `.csv` | 表格，只能讀 |
| `.pdf` | 文字，只能讀 |
| `.html`、`.htm`、`.xhtml` | 文件，只能讀 |
| `.txt`、`.log` | 照原樣顯示；在原始碼檢視裡編輯 |
| 程式碼，例如 `.py`、`.rs`、`.ts` 或 `Makefile` | 上色的程式碼，只能讀 |
| `.png`、`.jpg`、`.gif`、`.webp`、`.svg` | 圖片，點一下放大 |

檔案清單、<kbd>⌘P</kbd> 和資料夾搜尋不會列出程式碼、`.log`、`.xhtml` 和圖片，免得筆記被淹沒。這些檔案可以從連結打開，也可以按 <kbd>⌘O</kbd> 或用[命令列](cli.md)打開。

## 圖表

Mermaid 和 Graphviz 圖表由 rmdv 自己畫，不需要瀏覽器。把內容放進標了 `mermaid` 或 `dot` 的程式碼區塊：

````md
```mermaid
flowchart LR
  Draft --> Review --> Publish
```
````

## 數學式

| 位置 | 寫法 |
|---|---|
| 行內 | `$x^2$` 或 `\(x^2\)` |
| 獨立一行 | `$$…$$` |

大部分 LaTeX 數學式都能顯示，包括 `align`、矩陣、`\newcommand`，以及中文、日文和韓文。畫不出來的式子會顯示原始碼。

## 程式碼

程式碼區塊會依語言上色，支援 Rust、Python、JavaScript、TypeScript、Go、C、C++、Java、SQL、Bash、JSON、YAML、TOML、HTML、Markdown 等等。

## 其他 app 的筆記

rmdv 能讀從 Notion、Obsidian、Bear、Typora、Logseq 和 Apple 備忘錄匯出的筆記。除了標準 Markdown，這些也能正常顯示：

- Callout（`> [!note]`）、`<details>` 摺疊區塊，以及 Notion 的 `<aside>` 方塊
- `[[wikilinks]]`、`![[image.png]]`、`==highlights==` 和註腳
- `:emoji:` 代碼、`H~2~O`，以及會隱藏起來的 `%%comments%%`
- 單獨一行的 `![[另一篇筆記]]` 或 `![[另一篇筆記#標題]]`，會用一個框顯示那篇筆記，或其中那一段
- 寫在 `\[…\]` 或標了 `math` 的程式碼區塊裡的數學式
- 圖片寬度，例如 `![alt|300](a.png)`
- HTML 表格，以及 `<kbd>`、`<sub>`、`<mark>` 這類標籤

Notion 會在檔名後面加一長串代碼，rmdv 會把它藏起來。從 Notion 資料庫匯出的 `.csv` 會顯示成表格。

### 要改原始碼的寫法

大部分都可以像一般文字一樣直接編輯。輸入 `> [!tip]` 再按空白鍵，就會新增一個 callout。下面這些要按兩下，改它的原始碼：

- 可以摺疊的 callout（`> [!note]-`）、`<details>` 和 `<aside>`
- 單獨一行的數學式和 `![[另一篇筆記]]`
- 含有 `![[image.png]]`、`^[a note]` 或 `%%a comment%%` 的段落

直接在頁面上輸入的 `![[image.png]]`、`^[a note]` 和 `%%a comment%%`，要重新打開檔案才會顯示成該有的樣子。

### 照原樣顯示的寫法

單獨的網址、`^block-ids`、`[/]` 這類額外的待辦狀態，以及 Logseq 的屬性，在頁面上會照你打的文字顯示。rmdv 沒有外掛。

## PDF

rmdv 在你的電腦上取出 PDF 裡的文字，用和其他文件一樣的方式顯示，圖片會略過。掃描的 PDF 裡沒有文字，rmdv 會直接說明，並且可以改用預設的 app 打開。

## 網頁

rmdv 會顯示 HTML 網頁的文字，包括標題、清單、表格、程式碼、連結和圖片，但不套用樣式、不執行腳本，也不顯示直接畫在網頁裡的圖形。想看網頁原本的樣子，按右鍵選 **Open in Default App**。

## 舊式文字編碼

Big5、GB18030（GBK、GB2312）、UTF-16 和其他舊式編碼的檔案，打開來文字都正確，存檔時也會維持原本的編碼。

- 如果你輸入了該編碼沒有的字元，例如在 Big5 檔案裡打表情符號，rmdv 會改存成 UTF-8，並且告訴你。
- 這類檔案通常不會註明自己用什麼編碼，所以 rmdv 是用猜的。文字很短時可能猜錯而顯示成亂碼，但檔案本身不會受影響。
