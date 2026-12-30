---
title: 指令列與 AI agent
description: 讓腳本或 AI agent 打開檔案、跳到某一段，或查詢 rmdv 的狀態。
---

`rmdv` 指令可以打開檔案，也能控制開著的視窗。腳本或 AI agent 可以用它，直接把正在講的那一段翻給你看。安裝方式請看[安裝](install.md#the-rmdv-command)。

## 打開檔案或資料夾

```sh
rmdv notes.md
rmdv notes.md --line 42
rmdv notes.md --section "Install/Windows"
rmdv ~/notes
```

段落的寫法是從最上層的標題開始，一層一層往下，中間用 `/` 隔開。如果 rmdv 已經開著，檔案會開在那個視窗裡，否則會啟動 rmdv。

要讀別的程式輸出的內容，用 `-`：

```sh
git show HEAD:README.md | rmdv -
```

## 控制視窗

| 指令 | 作用 |
|---|---|
| `rmdv open <file>` | 打開檔案，可以加 `--line` 和 `--section` |
| `rmdv open-folder <folder>` | 打開資料夾 |
| `rmdv goto --section <path>` | 跳到某一段；用 `--line` 就跳到某一行 |
| `rmdv mode <mode>` | 切換到 `view`、`edit`（原始碼）、`mindmap` 或 `full-mindmap`（資料夾） |
| `rmdv search <words>` | 搜尋資料夾並顯示結果 |
| `rmdv reveal <file>` | 打開檔案，並在檔案清單裡標出來 |
| `rmdv current` | 輸出目前的檔案、行號、資料夾和模式 |
| `rmdv theme set <name>` | 換成 12 個主要[主題](settings.md#themes)之一 |
| `rmdv screenshot <file.png>` | 把視窗畫面存成圖片 |
| `rmdv resize <width> <height>` | 調整視窗大小 |
| `rmdv focus` | 把視窗帶到最前面 |
| `rmdv close` | 關閉視窗 |

`open`、`goto`、`mode` 和 `reveal` 也會把視窗帶到最前面。加上 `--no-focus` 就不會。設定裡的 **Focus window on agent navigation** 可以改變預設行為。

## 看懂回應

每個指令都會輸出一行 JSON：

```json
{"id":1,"ok":true}
{"id":1,"ok":false,"error":"section \"Setup\" not found"}
```

結束代碼 0 表示成功，1 表示 rmdv 拒絕了，2 表示連不上 rmdv 或指令寫錯。

## 不需要視窗的指令

`rmdv export` 把筆記寫成 [HTML 或 PDF](export.md)。`rmdv list-sections` 列出檔案裡的標題，以及可以給 `--section` 用的路徑：

```sh
rmdv list-sections notes.md | jq -r '.[].path'
```

在指令前加上 `--pretty`，JSON 會排得比較好讀。

## 讓你的 agent 知道

在你的 agent 指示檔裡，例如 `AGENTS.md` 或 `CLAUDE.md`，加上類似這樣的內容：

```md
When you point me to a Markdown file, open it for me at the right place:
rmdv open <file> --section "<Heading/Subheading>"
Run `rmdv list-sections <file>` to get the section paths.
```

如果只是想看 agent 寫了什麼，不需要這一步。rmdv 會自動[標出修改](changes.md)。

## 離線模式

rmdv 只有兩件事會用到網路：檢查更新，以及載入文件裡引用的網路圖片。`--offline` 會把兩者都關掉。

```sh
rmdv --offline untrusted.md
```

想每次都這樣啟動，就設定 `RMDV_OFFLINE=1`。如果 rmdv 已經開著，它會先離線，再打開檔案。也可以從指令面板用 **Turn Offline Mode On** 和 **Turn Offline Mode Off** 手動切換。
