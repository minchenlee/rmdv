---
title: 支援的檔案
description: 其他 app 的 Markdown、圖表、數學式、資料檔、PDF 和舊式文字編碼。
---

| 檔案 | 打開的方式 |
|---|---|
| `.md`、`.markdown` | 可以編輯的文件 |
| `.json`、`.yaml`、`.yml`、`.toml` | 程式碼，或攤開成[心智圖](mindmap.md#json-yaml-and-toml)；在原始碼檢視裡編輯 |
| `.tex` | 文件；在原始碼檢視裡編輯 |
| `.csv` | 表格，只能讀 |
| `.pdf` | 文字，只能讀（macOS 和 Linux） |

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
| 獨立一行 | `$$…$$`、`\[…\]`，或標了 `math` 的程式碼區塊 |

大部分 LaTeX 數學式都能顯示，包括 `align`、矩陣、`\newcommand`，以及中文、日文和韓文。畫不出來的式子會顯示原始碼。

## 程式碼

程式碼區塊會依語言上色，支援 Rust、Python、JavaScript、TypeScript、Go、C、C++、Java、SQL、Bash、JSON、YAML、TOML、HTML、Markdown 等等。

## 其他 app 的筆記

rmdv 能讀從 Notion、Obsidian、Bear、Typora、Logseq 和 Apple 備忘錄匯出的筆記。除了標準 Markdown，這些也都支援：

- Callout（`> [!note]` 和 Notion 的 `<aside>`）、可收合的 `<details>`，以及註腳
- `[[wikilinks]]`、`![[image.png]]` 和 `==highlights==`
- 圖片寬度，例如 `![alt|300](a.png)`
- HTML 表格，以及 `<kbd>`、`<sub>`、`<mark>` 這類標籤
- `:emoji:` 代碼和隱藏的 `%%註解%%`

Notion 會在檔名後面加一長串代碼，rmdv 會把它藏起來。從 Notion 資料庫匯出的 `.csv` 會顯示成表格。

有兩點和原本的 app 不同：`![[其他筆記]]` 會顯示成連結，不會直接帶出那篇筆記的內容；rmdv 也沒有外掛。

## PDF

rmdv 在你的電腦上取出 PDF 裡的文字，用和其他文件一樣的方式顯示，圖片會略過。掃描的 PDF 裡沒有文字，所以頁面會是空白的。

## 舊式文字編碼

Big5、GB18030（GBK、GB2312）、UTF-16 和其他舊式編碼的檔案，打開來文字都正確，存檔時也會維持原本的編碼。

- 如果你輸入了該編碼沒有的字元，例如在 Big5 檔案裡打表情符號，rmdv 會改存成 UTF-8，並且告訴你。
- 這類檔案通常不會註明自己用什麼編碼，所以 rmdv 是用猜的。文字很短時可能猜錯而顯示成亂碼，但檔案本身不會受影響。
