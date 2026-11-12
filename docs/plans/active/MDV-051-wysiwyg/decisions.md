# rmdv WYSIWYG 編輯 決策紀錄（MDV-051）

<!-- roadmap-mode skill。合約（roadmap.md）沒寫到的事，agent 選可以退回的做法，在這裡加一行，然後繼續做。
     驗收報告列出上次驗收後新增的行。最新的放最下面。 -->

| 日期 | 問題 | 選了什麼 | 理由 | 怎麼退回 |
|---|---|---|---|---|
| 2026-11-12 | roadmap 檔放哪裡 | `docs/plans/active/MDV-051-wysiwyg/roadmap.md`，不是 `plans/roadmap.md` | 這個 repo 的計畫都在 `docs/plans/active/` | `git mv` 到別的路徑，並改 roles.json 的 `roadmap` 欄位 |
| 2026-11-12 | 第 14 題選了「`.tex` 也要」，排在哪個里程碑 | 新增 M6，排在 M5 之後 | 「M5 = 給使用者用」是已同意的說法，不重編號；Markdown 先做完整，M0 的文件模型先設計成不綁定 Markdown | 把 M6 那一行移到想要的位置 |
