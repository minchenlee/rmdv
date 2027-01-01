---
title: 設定與主題
description: 每個設定的作用，以及怎麼加入自己的主題。
---

按 <kbd>⌘,</kbd> 打開設定，改了就立刻生效。

## Appearance（外觀）

| 設定 | 作用 |
|---|---|
| Match system appearance | 淺色模式用一個主題，深色模式用另一個 |
| Theme | 點一個主題就換過去 |
| Soft syntax colors | 讓程式碼的顏色柔和一點，任何主題都適用 |
| Window glass、Glass opacity | 讓視窗透出後面的桌面（macOS） |
| Font size | 和 <kbd>⌘+</kbd>、<kbd>⌘-</kbd> 相同 |
| Line spacing | 行距：Compact、Default 或 Relaxed |
| Text font | 內文的字型，從電腦裡的字型挑。程式碼和數學式維持原本的字型；選的字型沒有粗體時，粗體字用預設字型 |
| Chinese font | 中文字的字型，程式碼裡的中文也適用。字型裡沒有的字用預設字型 |
| Chinese characters | 使用預設字型時，簡體和繁體共用、但寫法不同的字（例如「芯」「片」）用哪一種字形。Auto 跟著系統語言清單裡的第一個中文；沒有中文時用繁體字形 |
| Toolbar | 一直顯示，或滑鼠移到上緣才出現 |

## Reading（閱讀）

| 設定 | 作用 |
|---|---|
| Reading width | 內文寬度：Narrow、Default、Wide 或 Full |
| Smooth scrolling | 跳轉時平滑捲動；系統設定減少動態效果時會停用 |
| Link previews | 滑鼠停在連結上，先看那篇筆記的前幾行 |
| Mark what changed | [標出](changes.md)上次讀過之後的新內容；關掉會刪除紀錄 |
| Status footer | 顯示字數和閱讀時間 |
| Show hidden files | 和 <kbd>⌘⇧.</kbd> 相同 |
| Mindmap auto-center | 讓選取的方塊保持在畫面內 |
| Scroll pans the mind map | 捲動時平移心智圖，而不是縮放 |

## Agent & CLI

| 設定 | 作用 |
|---|---|
| Focus window on agent navigation | 用[指令](cli.md)打開檔案時，把 rmdv 帶到最前面 |
| Command-line tool | 安裝 `rmdv` 指令（macOS 和 Linux） |

## Advanced（進階）

| 設定 | 作用 |
|---|---|
| Themes folder | 打開放自訂主題的資料夾 |
| Preferences file | 顯示 rmdv 把這些設定存在哪裡 |

## 主題

rmdv 有 41 個主題。設定裡排在前面的是 12 個主要主題：One Light 和 Dark、macOS Light 和 Dark、GitHub Light 和 Dark、Solarized Light 和 Dark、Gruvbox Dark、Nord、Dracula，以及 Tokyo Night。後面還有另外 29 個，例如 Catppuccin、Rosé Pine 和 Everforest。

## 加入自己的主題

執行 `rmdv theme dir` 看主題要放在哪裡，然後在那裡存一個 `.toml` 結尾的檔案：

```toml
name = "My Theme"
dark = true
extends = "one-dark"

[ui]
bg = "#1f2430"
accent = "#e5a06b"

[syntax]
keyword = "#c678dd"
```

`extends` 填 12 個主要主題之一的名稱，沒寫的部分就沿用那個主題。新主題會出現在設定裡，之後你改這個檔案，rmdv 也會跟著更新。

也可以匯入 VS Code 或 Base16 的主題：

```sh
rmdv theme import my-theme.json
rmdv theme import my-base16.yaml
```
