# rmdv WYSIWYG 編輯 決策紀錄（MDV-051）

<!-- roadmap-mode skill。合約（roadmap.md）沒寫到的事，agent 選可以退回的做法，在這裡加一行，然後繼續做。
     驗收報告列出上次驗收後新增的行。最新的放最下面。 -->

| 日期 | 問題 | 選了什麼 | 理由 | 怎麼退回 |
|---|---|---|---|---|
| 2026-11-12 | roadmap 檔放哪裡 | `docs/plans/active/MDV-051-wysiwyg/roadmap.md`，不是 `plans/roadmap.md` | 這個 repo 的計畫都在 `docs/plans/active/` | `git mv` 到別的路徑，並改 roles.json 的 `roadmap` 欄位 |
| 2026-11-12 | 第 14 題選了「`.tex` 也要」，排在哪個里程碑 | 新增 M6，排在 M5 之後 | 「M5 = 給使用者用」是已同意的說法，不重編號；Markdown 先做完整，M0 的文件模型先設計成不綁定 Markdown | 把 M6 那一行移到想要的位置 |
| 2026-11-12 | M5 前的隱藏開關用什麼 | 環境變數 `RMDV_WYSIWYG=1`，設定頁沒有項目 | 不改設定檔格式，使用者看不到 | 換成設定檔欄位；只改讀取的一個地方 |
| 2026-11-12 | 文件模型用樹還是平的清單 | 平的葉節點清單，巢狀寫在每個節點的 `path` | 游標、選取、虛擬化都是一維；原型的逐位元組切片可以直接沿用 | 只影響 `src/doc/`；M2 做巢狀清單時若不夠用，再改成樹 |
| 2026-11-12 | M1 怎麼分工 | 2 個 Opus 5.5 worker 平行：`gh-rmdoc-dev`（`src/doc/`）、`gh-rmedit-dev`（`src/edit/`），各自 worktree 和分支，共用一個 `target/`；WP3 整合等兩邊完成 | 兩邊寫入範圍不重疊；共用 target 省約 4 GB | 把分支 merge 回 `feat/wysiwyg` 後刪 worktree |
| 2026-11-12 | `Format::parse` 的參數 | 多一個 `ids: &mut Ids`（規格只有 `parse(source)`） | adapter 直接拿 NodeId 和 container key，不用佔位 id | 改回單參數，id 在 parse 後補 |
| 2026-11-12 | 斜體和粗體的原記號 | `Marks` 分成 `delim`（斜體）和 `strong_delim`（粗體） | `__*x*__` 兩者可以不同（D8） | 合併成一個欄位，失去混用記號的保真 |
| 2026-11-12 | M1 的 `Kind` 有哪些 | 只有 `Text` 和 `Opaque`；Code／Table／Image／Diagram／Rule 留到 M4 | 嵌入區塊用 Opaque 的 raw 交給 reader，M1 不用拆 | M4 加新的 `Kind` |
| 2026-11-12 | 區塊的原始寫法怎麼存 | `Syntax` 用字串欄位：opener、indent、closer、setext、crlf、no_eol；角色相符才沿用，否則用預設 | 簡單，原樣保留記號 | 換成列舉；只影響 `src/doc/` |
| 2026-11-12 | 編輯指令放哪裡 | 放在 `Document`（insert_text／delete／split／join_*／toggle_mark／set_block）；grapheme 邊界由 surface 算好再傳 `Pos` | doc 不依賴字型和版面 | 移到 surface 層 |
| 2026-11-12 | 編輯回報什麼 | `Change` 回報改到的節點範圍和增刪的 id；`top_level_blocks()` 給 App 建 `BlockId` | App 只重建改到的區塊 | 加欄位即可 |
| 2026-11-12 | 行首行尾的空白 | 寫成 `&#32;`／`&#9;` | 避免變成縮排程式碼或 hard break | 改成去掉空白（會改使用者的文字） |
| 2026-11-12 | 段落併入相鄰的 tight 清單 | 去掉兩者之間的空行 | 不然清單會變 loose | 保留空行，接受清單變 loose |
| 2026-11-12 | 空檔案 | 補 1 個 clean、raw 為空的段落 | caret 要有地方放；不改存檔內容 | 改成不補，由 surface 處理空狀態 |
| 2026-11-12 | 在節點開頭按 Enter | 上方插入空節點，原節點保持 clean；heading 尾端 Enter 得到段落 | 只改動到的行（gate 2） | 改成拆開原節點 |
| 2026-11-12 | 開檔時要不要逐節點驗證 | 不做「寫回再解析」驗證 | 開檔成本會變 2 倍；round trip 測試已涵蓋 demo/ 和 tests/ | 加一個 debug 驗證開關 |
| 2026-11-12 | 斜體怎麼畫 | surface 一律用 FAKE_ITALIC，CJK 也是（照 spec）；閱讀畫面目前是正體 | 照規格；差別留給 WP4 的平等關卡判定 | 改成跟閱讀畫面一樣 |
| 2026-11-12 | 沒有 caret 時按 Enter | 不放 caret，留給 WP3 | caret 的初始位置是 app 層的決定 | WP3 決定 |
| 2026-11-12 | 模組清單 | 多一個 `src/edit/view.rs`（View、layout、hit-test） | surface.rs 會太大 | 併回 surface.rs |
| 2026-11-12 | edit 測試的依賴 | 只有 `src/edit/tests.rs` import `app::Message` 和 `ImageCache`；edit 本體不 import app 或 doc | 嵌入列要用真的 reader 元件測 | 換成測試用的假元件 |
| 2026-11-12 | 共用 render.rs 的函式 | `for_text_runs`、`is_cjk_fallback_char` 改成 `pub(crate)`，不複製 | 字型 fallback 只維護一份 | 複製到 edit/ |
| 2026-11-12 | 標題的摺疊箭頭 | 留給 WP3 | 摺疊狀態在 app | WP3 決定 |
| 2026-11-12 | §12 嵌入風險 | 可行，不用 KeyedBody 退路 | `rich_edit_embed_state_survives_the_sliding_band` 等 3 個測試證明子元件狀態撐過滑動 | 改用 §12 的退路 |
| 2026-11-12 | 閱讀狀態下點嵌入列 | 不做事，不進編輯；已在編輯狀態才選整塊 | §6.1「沒有 caret 不能改文件」優先於 §4.5 | 改回點了就選整塊，但要擋掉裸鍵 |
| 2026-11-12 | 程式放 caret 時的 affinity | 預設 `Before`（接在前一個字後面） | cosmic-text 預設；打字後 caret 跟著剛打的字 | 改成 `After` |
| 2026-11-12 | Shift+方向鍵離開整塊選取 | anchor 放在 block 另一側的文字 | 選取能跨過嵌入區塊延伸 | 改成 Shift 時先取消整塊選取 |
| 2026-11-12 | 標點邊緣的強調 flanking（`**Note:**x`） | 排 M2，M1 不修 | 和 WP1 已知限制同一類；M2 有「特殊字元跳脫」 | 移到 M1 |
| 2026-11-12 | 從整塊選取用 Shift 延伸、那一側沒文字 | `Target::Range` 的端點可以是嵌入列的 key（byte 0） | 嵌入列要留在選取裡 | WP3 若不好處理，改成端點只落在文字列 |
| 2026-11-13 | 兩個會被讀成同一個的相鄰 bullet list（F3） | 換 marker，不合併：交易裡的那個 list 換成 `-`→`*`→`+` 中避開前後鄰居的一個；都不完全在交易裡時把前一個拉進交易再換 | 保留模型的結構，寫出後重新解析一致 | 改成合併成同一個 list |
| 2026-11-13 | 隨機編輯檢查的範圍 | `rich_doc_random_edits_reparse_to_model`：7 檔×40 輪×12 步、固定 seed；跳過 F5 類（mark 邊緣在字中、標點旁、交叉 span），約 9% 步 | F5 排 M2；其他都要一致 | M2 修好 F5 後拿掉跳過 |
| 2026-11-13 | 兩個同 marker 的 opaque bullet list，中間段落刪光後被讀成一個 list | 排 M2（opaque 不能換 marker） | 少見；M2 會把清單拆成可編輯的節點，問題自然消失 | WP4 碰到就先修 |
| 2026-11-13 | 編輯中的快捷鍵 | `rich_editing` 是獨立的 KeyContext 旗標；編輯中 app 只放行 ⌘S ⌘P ⌘⇧P ⌘O ⌘F ⌘⇧F ⌘T ⌘M ⌘⇧M ⌘⇧. ⌘, ⌘\ 和字級；⌘E＝行內 code、⌘B＝粗體由 surface 處理；Zen 從閱讀狀態用 ⌘E 進入 | Zen 的 editing 語意不同；編輯中 ⌘E/⌘B 要給文字格式 | 改放行清單 |
| 2026-11-13 | 搜尋框或 overlay 開啟時 | 移除 caret，回到閱讀狀態 | 按鍵不會留在 surface 上 | 保留 caret，按鍵路由給 overlay |
| 2026-11-13 | 視窗拖曳列吃掉 press | caret 保留，照常打字；surface 看得到的界外 press 和子元件吃掉的 press 結束編輯（WP2 #4） | 和原生編輯器一致 | 任何界外 press 都結束編輯 |
| 2026-11-13 | 標題摺疊箭頭 | M1 surface 不畫；摺疊走既有命令，列照 fold 隱藏 | M1 範圍 | M3 加箭頭 |
| 2026-11-13 | goto、scroll spy、大綱跳轉的幾何 | 不餵 HeightCache，用 View 幾何；rich 模式的 IPC goto 直接捲 View | 兩套高度來源會不一致 | 餵 HeightCache |
| 2026-11-13 | Zen 往返 | Zen 期間不更新 Document；離開 Zen 時 reparse，未改的節點保留 id | 只有一個寫入者 | Zen 期間同步 |
| 2026-11-13 | 外部改檔且 dirty | 讀到的內容和已存檔或目前文字相同時不出 bar（自己的寫入）；否則出 bar（D9）；不 dirty 時照舊 reload | 避免自己存檔觸發 bar | 一律出 bar |
| 2026-11-13 | 貼上、嵌入列的 Backspace 和打字 | 貼上按行切成段落（Markdown 貼上是 M2）；嵌入列後 Backspace 不動作；在選取的嵌入列上打字＝換成段落 | M1 範圍 | M3 做 Markdown 貼上 |
| 2026-11-13 | settle 時的搜尋 | rebuild_matches 會重設 match_idx | 簡單 | 保留目前 match |
| 2026-11-13 | gate 4：smart punctuation（閱讀畫面 `rmdv’s`、surface `rmdv's`） | M1 列為已知差異，surface 顯示原字元 | 編輯時顯示使用者打的字；`--`→`–` 會改變字元數，caret 對應變複雜 | 在 surface 加只影響顯示的替換 |
| 2026-11-13 | 標點邊緣的強調 flanking（F5） | 改在 M1 修（取代 11-12 那一行）：delimiter run 不能 flank 時，外側字母或空白寫成 `&#N;`；外層 `*` span 開著時，字中的 opener／closer 也一樣 | M1 gate 2 的 reparse 檢查在真 fixture 碰到 4 個（如 `## AppImage (no install)`）；reference 不改顯示的文字 | 改成調整 mark 範圍（會改使用者的格式） |
| 2026-11-13 | 隨機編輯檢查還跳過什麼 | 只剩 2 種：交叉 span；粗體和斜體在字中同一個邊緣一關一開（`*` run 相接）。正常量跳過 18／11,447 步；10 倍量 5 個 seed 跳過 0.1–0.2% | 兩種都要動 delimiter 演算法本身，排 M2（票 rmdv-wysiwyg-m2-flank） | M2 修好後拿掉跳過 |
| 2026-11-13 | gate 4 的容差 | 每份 demo 文件：不同的像素 ≤ 1.0%，而且 ink rows（一邊有墨跡、另一邊沒有的像素列）≤ 24（少於一行）。17 份實測最差 0.938%、19 列 | 剩下的差異都在行內（smart punctuation、CJK 斜體、表格 1 px）；版面位移（如軟換行）是幾百列，會被 ink rows 抓到 | 改 `PARITY_PIXELS`／`PARITY_INK_ROWS` |
| 2026-11-13 | gate 4：CJK 斜體（閱讀畫面正體、surface FAKE_ITALIC，單段 890 px；拉丁 2178 px） | M1 列為已知差異，surface 照 11-12 那一行維持 FAKE_ITALIC | 在容差內；改不改是產品決定，交 lead | CJK 字改畫正體，跟閱讀畫面一樣 |
| 2026-11-13 | WP4 審查 #1：writer 怎麼面對 CJK 強調改寫 | 每個 `*` run 要在「改寫有作用」和「沒作用」兩種讀法下都正確，任一種錯就把外側字元寫成 `&#N;`。所以 `**（x）**後` 在 dirty 節點會寫成 `**（x）**&#24460;` | 改寫有沒有作用要看整份檔（跳脫的反引號、前面 HTML 區塊的 ``` 行），單一節點的 writer 看不到；兩種都對就不必改 `Format` trait | 把文件層的 fence 狀態傳進 `write_node`，只在改寫確定有作用時省掉參照 |
| 2026-11-13 | WP4 審查 #2：字中的參照 | 先不寫字中參照，單獨 parse 一次寫出的節點；樣式和文字都一樣、且 CJK 改寫不碰它，就用這版，否則寫參照 | `**a*b***`、`**中*文***` 本來就對；只在需要時多一次 parse | 拿掉 `reads_back`，回到一律寫參照 |
| 2026-11-13 | 編輯中怎麼開關側欄（M1 試用，使用者決定） | 新增 ⌘\ 隨時開關側欄，加進編輯中的放行清單；編輯中 ⌘B 維持粗體，沒在編輯時 ⌘B 照舊開側欄。⌘\ 看字元，配置在 Backslash 位置給非拉丁字元時（注音的 `、`）看實體鍵。旗標關閉時 ⌘B 不變，⌘\ 也能開側欄。選單和指令面板的 Toggle Sidebar：旗標開顯示 ⌘\，關顯示 ⌘B | 編輯中 ⌘B 要給粗體，原本編輯中沒有鍵能開側欄 | 改 `is_sidebar_key` 和 `App::command_spec` |
| 2026-11-13 | M1 試用：CJK 斜體 | 維持 FAKE_ITALIC（使用者試用後說 ok） | 使用者決定 | CJK 字改畫正體，跟閱讀畫面一樣 |
| 2026-11-13 | M1 試用：行內 code 邊界 | caret 在 code 邊界分「在裡／在外」，只有 ←／→ 切換；code 兩側加間距（使用者決定） | 照 Notion；連打 code 不會斷，也能離開 | 回到 9ca7385（code 不 inclusive） |
| 2026-11-13 | 閱讀畫面的行內 code 兩側也加間距（M1 試用，使用者選 A） | `render.rs` 的 `Inline::Code` 前後各加一個 figure space（寬 `CODE_GAP_EM`），框往外伸 `CODE_INNER_EM`，常數和 surface 共用。旗標關時閱讀畫面也會變；跟著 M5 才釋出。gate 1 走訪改成 caret 和 `caret_inside` 都沒變才停，並斷言走到最後一個 text row 尾端 | 兩個畫面要一樣，gate 4 才過（2.281% → 0.938%）；caret 在 code 邊上分裡／外是使用者決定的行為，不是為了讓測試過 | 拿掉 `push_span` 的間距，gate 4 改回量沒間距的 surface |
| 2026-11-13 | gate 3 在完整 lib 平行跑、機器負載 15–50 時偶爾超過 1 ms | 不放寬門檻；驗收數字用單獨跑的結果。A/B（同一時段交替各 4 次）：b15e685 中位數 0.59–0.64 ms（有 1 次 1.33），970881d 0.57–0.74 ms，M1 試用修正沒有回歸 | 失敗來自和其他測試搶 CPU，不是程式變慢 | M5 前把 gate 3 移到單獨的 test target，或加跑前負載檢查 |
| 2026-11-13 | M2 開始時合併 main（D5） | 不用合併：origin/main d1f419b 已經在 feat/wysiwyg 裡 | 沒有新 commit | — |
| 2026-11-13 | M2 怎麼分工 | WP5＝gh-rmdoc-dev（`src/doc/`，`feat/wysiwyg-m2-doc`）；WP6＝gh-rmedit-dev（`src/edit/`、`src/app/`，`feat/wysiwyg-m2-surface`）；doc 先 commit API；測試名 `rich_text_structure_` 開頭；每包新的 Opus 5.5 審查後才合進 feat/wysiwyg | 和 M1 一樣的分法，寫入範圍不重疊 | 合併分支後刪 worktree |
| 2026-11-13 | 閱讀狀態點待辦方框 | 直接切換勾選，算一次編輯，可以 undo | 和 Notion 一致；不必先進編輯 | 改成要先進編輯 |
| 2026-11-13 | Shift+Enter、⌘⇧X | Shift+Enter＝手動斷行；⌘⇧X＝刪除線 | 和 Notion／Google Docs 一致 | 改鍵 |
| 2026-11-13 | 編號清單起始數字≠1 時閱讀畫面畫成 1（reader AST 沒有 start） | 修 reader：AST 帶 start，畫作者寫的數字；旗標關也會變，M3 報告告訴使用者，跟 M5 發佈 | 這是 reader 的 bug；修好兩個畫面一致 | 保留 reader 原樣，列為 gate 4 已知差異 |
| 2026-11-13 | ⌘K 在沒有選取的 caret 上 | 插入網址文字並設成連結，一個交易（doc `insert_link`），一次 undo | 兩步 undo 不自然 | surface 分兩步 |
| 2026-11-13 | WP6：編號清單的記號 | `1)` 和 `1.` 都畫成「1.」；數字從清單的起始數字算（`Document::item_markers`） | 閱讀畫面和 CommonMark 的 HTML 都不顯示 `)`；起始數字照 CommonMark | 在 `edit::Marker::Number` 加分隔符號 |
| 2026-11-13 | WP6：起始數字不是 1 的清單（原 gate 4 已知差異，已修） | orch 2026-11-13 決定修閱讀畫面：`Block::List` 加 `start`（parser 帶 `Tag::List(start)`，start≠1 才進 hash），`render_list` 從 `start` 算。surface 和閱讀畫面都顯示 3.、4.；`rich_text_structure_app_list_start_parity` 在容差內，`rich_text_structure_app_reader_draws_the_list_start` 旗標關也驗 | CommonMark 規定照作者寫的起始數字；修前測試失敗已確認 | surface 也從 1 算（已否決） |
| 2026-11-13 | WP6：編輯中點連結 | 閱讀狀態：單擊開連結（D12）。編輯狀態：單擊放 caret，⌘＋點擊開連結 | brief WP6 第 3 條；編輯中要能點進連結文字 | 編輯中也單擊開連結 |
| 2026-11-13 | WP6：⌘K 輸入框 | caret 下方一個小框（寬 360 px）。選取文字：把選取變成連結；caret 在連結上（含連結尾端）：顯示並修改網址，清空後 Enter 移除；caret 在一般文字：把網址當文字插入並設成連結（`insert_link`，一次 undo）。Enter 套用，Esc 取消；開著時 `KeyContext.rich_link_open` 擋掉 app 快捷鍵和 surface，caret 暫時拿掉，關掉時回到原位 | Notion／Claude Docs 的做法；caret 在一般文字時沒有要連的文字 | 改成一步 undo（需要 doc 的單一 transaction）；或 caret 在一般文字時 ⌘K 不動作 |
| 2026-11-13 | WP6：清單記號的重建範圍 | 結構改變（有節點移除、新列、或列的 levels 改變）時，重建改動前後相鄰的整個頂層區塊；打字只重建自己那列 | 插入一項後，後面每一項的編號都會變 | 每次都重建整個區塊（gate 3 風險） |
| 2026-11-13 | M2：hard break 在文字開頭或結尾 | 寫出時省略 | Markdown 沒辦法在段落頭尾寫 hard break | 改成換成空格 |
| 2026-11-13 | M2：新打的 hard break（Shift+Enter） | 寫成 `\` 加換行；讀進來的照原樣（兩個以上空白或 `\`） | 行尾空白容易被編輯器刪掉 | 改成兩個空白 |
| 2026-11-13 | M2：待辦方框存在哪 | `Syntax.task`，只在項目的第一個葉節點；空的待辦項目寫成沒有方框的空項目，有文字後才寫方框 | `- [ ]` 單獨一行會讀成文字 `[ ]` | 空項目寫成 `- [ ] `（行尾空白） |
| 2026-11-13 | M2：容器前綴 | `Syntax.levels` 每個 container 一個 `Prefix`（含 key）；`Format::relevel` 只重算 key 不符、換了所屬清單、或「是不是項目第一個葉節點」改變的層；交易後面那個葉節點的這個狀態變了就拉進交易 | 沒動到的層保留作者的寫法（gate 2） | 一律用預設前綴重寫 |
| 2026-11-13 | M2：新項目的編號 | 前一項 +1；同清單其他項目（至少 2 個）全寫 1 時寫 1；在最前面時用下一項的號碼；delimiter 和空白照抄鄰項 | 照 brief；不重新編號沒改到的行 | 整個清單重新編號 |
| 2026-11-13 | M2：段落後面接一個不能打斷段落的清單（第一項是空的，或有序但不從 1 開始）、同一項目裡兩段相鄰 | 中間放空行，外層清單變 loose；清單的 tight 在結構編輯後從 gap 重算，改變時整個清單進交易 | `- a\n  -` 會被讀成 setext 標題；模型要和重新解析一致 | 不允許產生這種狀態 |
| 2026-11-13 | M2：內容從 marker 下一行開始的項目（`-\n  - b`） | 一個空的文字葉節點加後面的內容（M1 是整個 Opaque） | 隨機編輯會產生這種檔 | 維持 Opaque |
| 2026-11-13 | M2：indent／outdent 的範圍 | 第一個選取葉節點最內層項目那一層、選取碰到的項目，連子項目一起動；項目裡有 Opaque（code、表格）時不動（回 None）；outdent 時同一子清單後面的項目變成被移動項目的子項目 | Opaque 的 raw 要重加前綴，還沒做 | 做 Opaque 重加前綴 |
| 2026-11-13 | M2：Backspace 在項目開頭 | 拿掉最內層的 item（連 list）或 quote；項目裡後面的葉節點和前一個合併；空的巢狀項目和前一個合併；set_block(None) 讓空段落離開所有清單 | 空段落不能是項目裡後面的區塊（寫不出來） | 巢狀項目整個拿掉所有清單 |
| 2026-11-13 | M2：Enter 在空項目 | 巢狀時 outdent 一層；最外層時變段落 | 照 brief | — |
| 2026-11-13 | M2：input rules | `1. `（只接受 `.`）、`[] `、`[ ] `、`> `；`[] ` 在沒方框的項目開頭也觸發，所以 `- [ ] ` 會先變 bullet 再加方框 | spec 6.4 只列 `1. ` | 加 `1) ` |
| 2026-11-13 | M2：兩個會被讀成一個的相鄰有序清單 | 和 F3 一樣換 delimiter（`.`↔`)`） | 保留模型結構 | 合併 |
| 2026-11-13 | M2：⌘K | `insert_link(text, url)` 一個交易；有選取時等於 `set_link`；caret 在連結裡時 `set_link` 改 URL，空 URL 拿掉連結 | lead 要求 | — |
| 2026-11-13 | M2：交叉 span 與字中邊緣相接（`rmdv-wysiwyg-m2-flank`） | 重開的 span 換另一個強調字元（`*`↔`_`），`fix_flanking` 補 `_` 在字中的規則，並拿掉 `tests.rs`／`gate_tests.rs` 的 `flanking_limited` 跳過（取代第 37、50 行） | 重開的部分讀回來 `delim` 會不同，但 `same_style` 一樣、下次寫出結果也一樣，所以穩定；隨機檢查與 gate 2 全過不再需要跳過 | 改用 entity 或恢復 `flanking_limited` 跳過 |
| 2026-11-13 | M2：含 `Opaque` 的項目 `indent`／`outdent` | `Format::relevel` 也重寫 `Opaque.raw` 的容器前綴（依舊→新 `levels` 逐行剝除與補上），`relabel` 同步改 `Opaque.raw`，拿掉 `indent`/`outdent` 的 `!is_text()` 拒絶（取代第 71 行的暫緩） | 程式碼區塊、表格等在清單項目內就能跟著縮排／退排並維持 round trip | 在 `indent`／`outdent` 加回 `!n.is_text()` 檢查並還原 `relevel` |
| 2026-11-13 | M2：項目首行是縮排程式碼與其 `outdent` 寫出（`7a86e5b`） | (a) `dirty` 的縮排程式碼（`Opaque`）緊接在會吞掉該縮排寬度的項目且中間僅有空白 gap 時，`Document::build` 呼叫 `avoid_list_swallow` 改寫成 fenced code（```` ``` ````）；(b) 解析 item 首行即為 `Indented` 程式碼區塊時，`indented_code_prefix_end` 在 marker 後只吃最多 1 個空白 | CommonMark §5.2 規定 item 首行為縮排程式碼時 marker 最多只佔 1 個空白，否則 `outdent` 會失去縮排變成段落；且緊接 `- a` 後的 4 欄縮排程式碼重讀會被吞回 `- a` 成續接段落，改寫為 fenced code 才能結束前清單並維持 round trip | 拿掉 `Document::build`／`Format::avoid_list_swallow`，並將 `Tag::CodeBlock(Indented)` 改回走 `opaque`（移除 `indented_code_prefix_end`） |
| 2026-11-13 | M2：`run_rules` 的 no-op 判斷範圍 | `run_rules` 在 `reshape` 後若 `role`、`path`、`syntax.task` 均未改變就取消觸發（對所有 block input rule 生效，例如已在 H1 開頭再打 `# ` 保留字面文字） | 沒有結構改變時保留使用者打的字 | 只對 `BlockChange::Task` 判斷 |
| 2026-11-14 | WP6：閱讀畫面與 surface 清單記號欄寬隨位數變寬、不換行（lead 決定） | 抽出共用 `text_layout::marker_col_width_for_label`（`max(28.0, 0.62 * body_size * chars)`），`render.rs` `render_list` 與 `surface.rs`/`view.rs` 共用此欄寬並保留 `.wrapping(Wrapping::None)`；補 `rich_text_structure_app_wide_list_marker_does_not_overlap_text` 驗證 `2024.` 與 1.5x `100.` 不重疊不裁切 | 記號欄寬固定 28 px 在 `Wrapping::None` 下大號碼或放大字體會壓到正文 | 恢復固定 `28.0` 並拿掉 `Wrapping::None` |
| 2026-11-14 | Worker 執行環境 | 從 M2 中段起，worker 一律用 `agy --model gemini-4-hydrogen-high --effort high`（使用者 2026-11-13 指示，蓋過 roadmap 授權範圍寫的 claude-opus-5-5）；審查仍用新 context 的 Opus 5.5 subagent | 使用者指示 | 改回 `claude --model claude-opus-5-5` |
| 2026-11-14 | M3：`/` 選單（lead 決定） | 編輯狀態下，在空的文字列開頭打 `/` 開選單，浮在 caret 下方；項目順序：內文、標題 1、標題 2、標題 3、項目清單、編號清單、待辦、引言、程式碼、分隔線；接著打的字篩選（英文與中文名稱，不分大小寫）；↑↓ 選、Enter 套用、Esc 或沒有符合時關閉並保留打的字；套用時刪掉 `/` 與篩選字，一次 ⌘Z 還原成 `/篩選字` | 照 Notion／Obsidian 常見做法；只在空列開頭觸發，不擋一般打 `/` | 拿掉觸發，只留區塊選單的「轉換成」 |
| 2026-11-14 | M3：拖曳把手與區塊選單（lead 決定） | 編輯狀態下滑鼠停在某列時，左側 gutter（內容左緣往左 20 px、16 px 寬）出現六點把手；拖曳移動一個「區塊單位」（清單項目連同子項目；其他節點只動自己，標題不帶整節），落點畫 2 px accent 色橫線；點把手開區塊選單：轉換成…、複製一份、刪除、複製為 Markdown | 拖曳單位與 ⌥↑↓ 相同，行為一致；標題帶整節留給大綱面板 | 拿掉把手，只留 ⌥↑↓ |
| 2026-11-14 | M3：⌥↑／⌥↓ 移動範圍（lead 決定） | 移動 caret 所在的區塊單位：清單項目和同層兄弟項目交換（連同子項目），在清單第一項／最後一項時不動；頂層節點越過上一個／下一個頂層單位，連續的清單或引言算一個單位；不跨出容器（跨容器用拖曳）；caret 跟著節點走；一次 ⌘Z 還原 | 鍵盤移動要可預測、不意外改變巢狀 | 改成逐列移動並允許跨出容器 |
| 2026-11-14 | M3：選取工具列（lead 決定） | 有非空文字選取時（滑鼠放開後，或 Shift＋方向鍵停 300 ms 後）在選取上方出現：粗體、斜體、刪除線、行內 code、連結、轉換成…；打字、Esc、選取收起時隱藏；選取跨到 embedded 列時，行內格式按鈕停用，只留「轉換成…」 | 和 ⌘B／⌘I／⌘E／⌘K 用同一組編輯指令 | 拿掉工具列，只留快捷鍵 |
| 2026-11-14 | M3：貼上判斷（§6.7 細節，lead 決定） | 剪貼簿文字的 hash 等於上次 rmdv 內部複製的 hash → 插入記住的節點；否則把文字照 Markdown 解析，結果多於一個區塊或有一個非段落區塊時當 Markdown 插入，否則當純文字插入（單行的 `**x**` 保持字面）；hash 用 std `DefaultHasher` 算正規化換行後的純文字；整次貼上一個 transaction、一次 ⌘Z | 「含區塊語法」用解析結果判斷比 regex 可靠 | 一律當純文字貼上 |
| 2026-11-14 | M3：編輯畫面的標題摺疊箭頭（M1 已知限制） | 滑鼠停在標題列時，gutter 出現和閱讀畫面相同的摺疊箭頭；摺疊隱藏到下一個同級或更高標題為止的列；caret 移進被摺疊的範圍（搜尋、大綱跳轉、方向鍵）時自動展開；摺疊狀態不寫進檔案 | 讓編輯與閱讀畫面一致 | 編輯狀態下不畫箭頭 |
| 2026-11-14 | M3：有序列表局部重編與全 `1.` 保留 | `move_unit`、`move_unit_to`、`duplicate_unit`、`delete_unit` 在目標列表全寫 `1.` 時維持 `1.`；否則只標髒並更新受移動或新插入的項目本身使其接續前後文序號，未碰觸的兄弟列保留 `!dirty` 與原文（gate 2） | 兼顧排序直覺與 gate 2 未編輯列不改動原則 | 每次結構操作整條列表全部重編號（違反 gate 2） |
| 2026-11-14 | M3：`insert_block` 單筆取代 `/篩選字` 與 `Code`/`Rule` 遊標（msg 2c586706） | `/` 選單不先刪文字，由 `insert_block` 在單筆 transaction 內用新 `NodeId` 取代含 `/...` 或 `／...` 的文字節點（`removed` 保留原節點），一次 ⌘Z 還原 `/篩選字` 與原遊標；`Code` 建 fenced `Opaque` 並停留在該節點，`Rule` 建 `---` 並補尾段空段落且遊標落在該空段落 | 符合 spec §6.4 單次復原並讓 `/` 插入後可立即輸入 | edit surface 先 `delete_selection` 再建節點（需按兩次 ⌘Z） |
| 2026-11-14 | M3：區塊轉換與貼上 / 容器細節 | `convert` 在 `Text`↔`Code` 時保留外層 `Quote`，將 `Opaque`（含 indented code）逐行轉回 `Paragraph`；`paste` 採用 `EditKind::Structure` 避免同節點連續貼上或與前後打字合併進同一 undo step；空項目首葉（`-` 後接子項）於 `separator`/`fix_gap` 不插空行且 `marker_of` fallback `item_opener` 以維持 CommonMark 結構一致 | 確保每筆貼上對應一次 ⌘Z、跨 `*`/`-` 清單與巢狀空項皆可 round-trip | 沿用 `EditKind::Typing` 讓貼上被歷史合併，或貼後整份重排 |
| 2026-11-14 | M3：有序清單首項異動保留起始號碼（lead 決定） | 非全 `1.` 的有序清單當項目移入或離開 index 0（`move_unit`、`move_unit_to`），或 `delete_unit` 刪掉第一項時，新的第一項也標髒並寫成清單原本的起始號碼，讓清單顯示號碼不變；其餘未碰觸的兄弟列仍維持 `!dirty` 與原文（gate 2） | 保持 CommonMark 清單顯示起始號連續不跳號，且不誤髒其餘兄弟列 | 只改被移動項本身而不改新第一項（會使原本起始號變成第 2 項號碼） |
| 2026-11-14 | M3：貼上 Markdown 尾段文字併入最後貼上文字節點（lead 決定） | 貼上 Markdown 時，選取之後的剩餘文字接到最後一個貼上的文字節點（例：`> hello\| world` 貼 `# T\n\n- u` → `> - u world`）；保留現有行為 | 貼上後的句子延續符合編輯器直覺 | 強制拆成新段落（把行內貼上的尾段斷成獨立段落） |
| 2026-11-16 | M3fix：分隔線輸入規則（`---`／`***`／`___`，lead 決定） | 在頂層（清單外、引言外、非 inline code）段落整段剛好成為 `---`、`***` 或 `___` 時，透過共用 `Document::replace_with_rule` 轉為 `---` 與尾段空段落、caret 落在該空段落；1× ⌘Z 還原原文與尾端 caret（前有字、setext 軟換行、code 內、全形不觸發） | 與 `/` 選單 Divider 路徑一致且避免 setext／文字行誤觸發 | 從 `markdown_write::INPUT_RULES` 移除 `BlockChange::Rule` 項目，並拿掉 `input_rules.rs` 與 `Document::run_rules` 的 `BlockChange::Rule` 分支 |
| 2026-11-16 | M3fix：⌥↑／⌥↓ 容器邊界跳出一層與頂層清單越界合併（lead 決定，取代第 92 列） | `move_unit` 同層仍有兄弟時維持交換；到邊界時，巢狀項目連同子項目跳出一層成父項目正前／正後兄弟並依新容器調整種類（有序／無序／待辦），頂層（或引言直屬）清單項目越過相鄰單位並在鄰接同種清單時併入，引言內單位跳出引言；直到文件最頂或最底無處可去才回 `None`（並修 `split_lists` 在候選列表兩側標記受阻時改拉另一側重標） | 讓單項多層巢狀清單（如 `1. a > 1. b > 1. c`）與邊界單位可用 ⌥↑↓ 自然移動 | 移除 `Document::move_unit` 邊界呼叫 `escape_move_target` 改回 `return None`（恢復第 92 列不跨邊界） |
| 2026-11-14 | M3：WP8 拖曳把手、閾值與落點容器推斷 | 把手位在內容左緣往左 `20 px`（`16×20`），移動 `< 4 px` 放開開區塊選單、`>= 4 px` 進入拖曳並於視窗上下邊緣自動捲動、Esc 取消且維持編輯；`drop_target_for` 依目標列 `path` 尾端是否為 `Item` 決定同層項目插入或容器頂層放置（`before: None` 落到檔尾頂層） | 區分點擊開選單與拖曳排序，並與 WP7 `DropTarget.path` 語意一致 | 一律將 `DropTarget.path` 設為空或把拖曳限制在同層 |
| 2026-11-14 | M3：WP8 浮動 `/` 選單與選取工具列隔離、時機與失焦關閉 | `/` 選單與選取工具列均以 `responsive` 內 `pin(opaque(card))` 疊於 `Surface` 上方攔截點擊與滾輪不穿透；選取工具列於滑鼠拖放立即出現、鍵盤選取以 `sel_bar_gen` 守衛 300 ms debounce，並於打字、`Esc`、選取收起、`⌘K` 與 `WindowUnfocused` 關閉；跨 embed 時停用行內格式鈕保留 `Turn into` | 避免浮動卡片內部留白點擊穿透到編輯面且避免舊計時器在取消後誤開 | 只包內層按鈕或不做 generation 檢查 |
| 2026-11-14 | M3：WP8 摺疊箭頭可見性與右鍵／指令選單 | 編輯與閱讀共用 gutter 標題摺疊箭頭（已摺疊或滑鼠懸停才畫，24×24、14 px 圖示，`st.muted`）；方向鍵與 Undo 進入隱藏區塊前呼叫 `unfold_to_reveal_in` 展開；擴充 `MenuEntry::Submenu` 支援鍵盤左右展開與懸停切換；編輯右鍵選單提供 `Copy`/`Cut`/`Copy as Markdown`/`Paste`/`Select All`，指令面板僅在 `self.rich.enabled` 時顯示 `Copy as Markdown` | 符合 D13 flag-off 零改動且讓編輯與閱讀摺疊、複製體驗一致 | 長駐繪製所有標題箭頭或修改共享選單列固定清單 |
| 2026-11-14 | M3：拖曳落點在容器與外層邊界時依游標 x 決定深度（lead 決定） | 落點位在容器最後一列與容器外下一列之間（或 `before: None` 檔尾）時，`drop_slot_at(local)` 依游標 x 相對上一列文字左緣（清單含記號欄、引言為文字左緣）以右或以左決定是否留在上一列容器或放回外層，`line_x` 畫在對應縮排深度，並在 `MoveUnitTo` 套用 `depth` | 讓拖出清單／引言或接續清單末項可由水平位置預覽與決定 | 固定放到外層 `path: []` 或要求二次移動 |
| 2026-11-17 | M3：⌘K 折疊前綴避開搜尋列、指令面板與 ⌘⇧K（flag-off 行為微調） | 在 `src/app/keys.rs` 的 `FoldChordStart` 分支加入 `!mods.shift() && !overlay_open && !focused`，使搜尋列聚焦（`search_open`）、彈窗開啟（如指令面板）或按 `⌘⇧K` 時皆不進入 `fold_chord_pending`（同時影響 flag-off 與 rich 閱讀態） | 搜尋列輸入或指令面板開啟時按 `⌘K`、以及 `⌘⇧K` 都不應啟動文件折疊前綴 | 從 `src/app/keys.rs` `"k" \| "K"` 的 `FoldChordStart` 守衛移除 `!mods.shift()`、`!overlay_open`、`!focused`（並還原對應測試 `rich_find_bar_and_palette_focused_cmd_k_starts_no_fold_chord`） |
| 2026-11-17 | M3 驗收：使用者確認拖曳深度規則與 3 個 flag-off reader 改變（使用者決定） | 保留「拖到清單最後一項下方時，游標 x 決定深度，直直拖出清單」；保留有序清單照作者起始號碼、行內 code 兩側間距、清單記號欄隨位數變寬（10 項以上文字右移約 2 px），M5 隨發佈出去 | 使用者 2026-11-17 試用後回覆「這樣可以」「三個改變都保留」 | 不需要退回 |
| 2026-11-17 | M3fix2：浮動選單改回實心（使用者回饋） | 將 `src/theme.rs` 的 `floating_menu_bg` 改為不透明實心 `popover()`（alpha 1.0，移除 `FLOATING_MENU_ALPHA` 0.88），保留統一外觀、只亮單列高亮、無中文提示、對比地板與實心無透字測試 | Iced 0.14 沒有背景模糊（backdrop blur），半透明會讓下面的文字透出來干擾閱讀 | 在 `src/theme.rs` 把 `floating_menu_bg` 的 alpha 改回 `0.88`（並恢復對 `fg`/`muted` 的半透明加強與透字測試） |
| 2026-11-17 | M3fix2：標題開頭輸入 `# `–`###### ` 改變標題層級（lead 決定，標題部分取代第 87 列） | `InputRule::Block` 在 `BlockChange::Heading` 且 `!node.is_item()`、前綴不在行內 code 時也允許現有 `Role::Heading(_)` 於開頭觸發（含全形 `＃`／全形空白），`run_rules` 對 `BlockChange::Heading` 跳過同型 no-op 擋下（同層如 H2 開頭打 `## ` 照樣吃掉前綴、不留字面 `#`），`reshape_after` 清除 `syntax.setext` 與 `syntax.closer` 使原先的 setext 標題在變換後以 ATX 寫出，caret 置於 `0`，1× ⌘Z 還原原文與原層級；`- `、`1. `、`> `、`[] `、`---` 在標題開頭仍不觸發 | 與段落輸入習慣一致，避免已存在標題開頭補 `# ` 卻留下字面 `#`，並避免對未變形同級輸入留下多餘 `##` | `src/doc/input_rules.rs` 恢復僅允許 `Role::Paragraph`、`Document::run_rules` 移除 `!matches!(to, BlockChange::Heading(_))`（恢復第 87 列標題行為）、`reshape_after` 移除 `setext`/`closer` 清除，並還原 `rich_text_structure_doc_block_rule_noop_keeps_text` |
| 2026-11-17 | M4：富區塊的節點種類（lead 決定） | `Kind` 新增 `Code { lang, text }`、`Table(Table)`、`Image { url, alt, title }`（獨佔一段的圖片）、`Diagram { kind, source }`（mermaid／dot 圍欄與 `$$` 數學）、`Rule`；表示不了的仍是 `Opaque`（逐節點判斷，D10）。沒編輯的節點照 `raw` 寫回；改過的只重寫自己 | 照規格 §4.1；讓每種區塊有自己的編輯器 | 該種類退回 `Opaque`（唯讀，reader 照畫） |
| 2026-11-17 | M4：程式碼區塊編輯（lead 決定） | 在區塊內原地編輯，用現有 `highlight::highlight` 上色（只重算被編輯的區塊）；Enter 換行；Tab 插入空白到下一個 4 的倍數、⇧Tab 減少行首空白；↑ 在第一行、↓ 在最後一行離開區塊；在最後一行的空行按 Enter 兩次離開並刪掉多出的空行；空的程式碼區塊按 Backspace 變回空段落；輸入規則與 Markdown 跳脫在區塊內都不作用；語言選單在區塊右上角（可打字篩選，含「純文字」），寫成 fence info string；保留原本的 fence 字元與長度，內容含 fence 字元時自動加長 | 接近 Notion／Claude Docs 的程式碼區塊手感 | 改回唯讀嵌入 |
| 2026-11-17 | M4：表格儲存格編輯（lead 決定） | 每個儲存格是一列文字（行內樣式可用）；Tab／⇧Tab 前後格，最後一格按 Tab 新增一列；Enter 移到下一列同欄，最後一列按 Enter 新增一列；表格右鍵選單：上方／下方插入列、左側／右側插入欄、刪除列、刪除欄、刪除表格；儲存格內的 `\|` 寫成 `\\|`；只重寫被改的那一列（對齊列只在增刪欄時重寫），不重新補齊其他列的欄寬 | 編輯局部性（gate 2）優先於排版整齊 | 改成整張表重寫並補齊欄寬 |
| 2026-11-17 | M4：圖表與數學式編輯（lead 決定，照 D11） | 單擊已畫好的圖表／數學式，在區塊正下方開等寬原始碼編輯框；上方預覽在最後一次按鍵後 200 ms 重畫；Esc 或點外面關閉並提交；編輯框內打字是一般 transaction，⌘Z 可還原；原始碼錯誤時預覽保留上一次成功的圖，並在編輯框下方顯示錯誤訊息。`Opaque` 節點雙擊用同一個編輯框（D10），提交後把該段重新解析成節點 | 照 D10、D11 | 改回唯讀 |
| 2026-11-17 | M4：圖片貼上與拖入（lead 決定） | 剪貼簿有圖片時貼上：存成文件旁 `assets/image-YYYYMMDD-HHMMSS.png`（重名加 `-2`、`-3`），插入獨佔一段的 `![](assets/…)`；拖入圖片檔：檔案在文件所在資料夾樹內就直接用相對路徑，不在就複製進 `assets/`；只處理 png／jpg／jpeg／gif／webp／svg；拖入 `.md` 等其他檔案維持現有開檔行為；只在旗標開、文件可編輯時作用；未存檔的新文件（沒有路徑）不接受貼上圖片並顯示提示 | 檔案仍是可攜的 Markdown，圖片跟著文件走 | 拿掉圖片貼上／拖入 |
| 2026-11-17 | M3fix3：選取工具列改回內容收縮寬度並以版面右對齊取代固定 `SEL_TOOLBAR_W`（取代 `157d730`） | 移除 `src/app/rich.rs` 的 `SEL_TOOLBAR_W = 262.0` 與工具列 `.width(Fixed)`；`bar` 自然收縮使左右內距皆為 `MENU_PAD`，展開 `Turn into` 時以 `column![...].spacing(4).align_x(Alignment::End)` 自動讓下拉與工具列右緣對齊，並用私有 `clamped_pin` 依實際 layout 寬高將卡片夾在視窗內邊界 `8 px` 內 | 固定 `262.0` 比按鈕實際寬度大（尤其與實際字型 Inter / 測試預設字型各有差異），導致 `Turn into ▾` 右側出現多餘留白 | 恢復 `src/app/rich.rs` 的 `SEL_TOOLBAR_W` 與 `bar.width(Length::Fixed(SEL_TOOLBAR_W))`，並用兩個 `pin` 以 `left + SEL_TOOLBAR_W - SEL_TURN_INTO_W` 手動對齊 |
| 2026-11-17 | M4 WP9：表格儲存格選取與游標模型（`CellPos`＋`TableSelection`） | 保持既有 `Pos { node, byte }` 與 `Selection` 結構不變，於 `Document` 與 `Transaction` 並存 `TableSelection { node, cell: CellPos { row, col }, anchor, head }`（`row == 0` 為表頭、`row >= 1` 為資料列 `row - 1`）；當 `table_selection` 存在時，`toggle_mark`、`set_link`、`remove_link`、`insert_link`、`selected_text`、`delete`、單字元行內 input rules 與 `undo`/`redo` 自動作用於該儲存格 | 不破壞既有 >100 處 `Pos` 呼叫端，並讓表格儲存格直接共用行內樣式、連結與歷史紀錄 | 將儲存格座標塞進 `Pos` 或由呼叫端自行維護格內樣式 |
| 2026-11-17 | M4 WP9：表格逐列局部寫回（`TableSyntax`）與格內 code 的 `\|` 跳脫 | `Syntax.table: Option<TableSyntax>` 記錄剝除容器前綴後的表頭列、對齊分隔列與各資料列原文及 `dirty` 旗標；`edit_cell`／`insert_row`／`delete_row` 只標髒受影響的列並保留對齊列與其他列原文，`insert_col`／`delete_col` 才標髒對齊列與全列；`Context::TableCell` 於一般文字與行內 code 內均將 `\|` 寫成 `\\|`（GFM §4.10） | 滿足第 113 列局部性（gate 2）並確保格內 `` `x\|y` `` 重新解析後不分欄 | 每次表格編輯重寫整張表或格內 code 不跳脫 `\|` |
| 2026-11-17 | M4 WP9：`Kind::Image` 同時保留 `title` 與外層 `link`、以及 `assets/` 純函式 | `Kind::Image { url, alt, title, link }` 同時支援圖片標題與單張連結圖片（徽章 `[![alt](url "title")](href)`），僅在段落只含單張 inline 圖片且 `alt` 為單行純文字時解析為 `Kind::Image`，其餘維持 `Opaque`；提供純函式 `is_supported_image_ext`、`pasted_image_asset`、`dropped_image_asset` 計算磁碟路徑與相對網址 | 同時符合規格 §4.1 `link` 與 brief `title`／連結圖片 round trip，且讓 `src/doc` 不碰檔案系統 I/O | 拆成兩種節點或在 doc 層直接寫檔 |
| 2026-11-17 | M4 WP9：程式碼與圖表圍欄／分隔線語法欄位獨立於 `Syntax.opener` | 在 `Syntax` 新增 `fence`、`fence_indent`、`fence_ws`、`indented`、`code_empty_fence`、`diagram_info`、`rule_marker`，避免清單項 `Format::relevel` 覆寫 `Syntax.opener` 時沖掉 `graphviz` 別名或 `***`／`___` 分隔線記號；縮排程式碼設語言或內容變全空白時自動轉為圍欄寫出 | 清單項目內的圖表、程式碼與分隔線在縮排／移動後仍保留原圍欄與記號 | 共用 `Syntax.opener`（在清單內 `relevel` 後會遺失原記號） |
