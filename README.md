# Ferret

以純 Rust 撰寫的快速全文搜尋 GUI 工具，適用於 Windows。

無需安裝任何外部執行檔——搜尋功能完全由內嵌的 ripgrep 函式庫驅動。

---

## 功能特色

- **即時串流結果** — 比對到的行立即出現在表格中，無需等待搜尋完成
- **多種搜尋模式** — 支援正規表達式 / 純文字 / 全詞比對，可選擇忽略大小寫
- **副檔名篩選** — 自動掃描所選目錄並列出可用副檔名；同時支援 ripgrep 內建型別別名（`rust`、`py`、`sql` 等）
- **虛擬化結果表格** — 數百萬筆結果也不卡頓
- **欄寬可拖曳調整** — 寬度透過 egui memory 跨階段持久化
- **點擊列複製路徑** — 點任意結果列即將檔案路徑複製至剪貼簿
- **深色 / 淺色主題** 一鍵切換
- **Ctrl + 滾輪** 縮放整體 UI
- 透過 `ignore` 套件自動尊重 `.gitignore` 及隱藏檔案
- UTF-16 BOM 檔案自動轉碼；UTF-8 檔案走 memory-mapped 零拷貝搜尋

---

## 截圖

> _首次執行後可在此補上截圖_

---

## 建置

只需 Rust stable toolchain，無其他系統依賴。

```powershell
cargo build --release
# 輸出：target\release\Ferret.exe
```

開發快速執行：

```powershell
cargo run
```

---

## 使用方式

1. 點擊 **OPEN**（或直接輸入路徑）選擇搜尋目錄。
2. 在 **SEARCH** 欄位輸入搜尋關鍵字。
3. 視需要調整 **Match Case**、**Whole Word**、**Regex** 或副檔名篩選。
4. 按下 **Enter** 或點擊 **⏎** 按鈕開始搜尋。
5. 點擊任意結果列，即將該列的檔案路徑複製至剪貼簿。
6. 搜尋進行中可點擊 **⏹** 按鈕（或再次按 Enter）取消。

---

## 架構

| 檔案 | 職責 |
|------|------|
| `src/main.rs` | 程式進入點，`eframe` 視窗初始化 |
| `src/app.rs` | `FerretApp` — UI 佈局與事件協調 |
| `src/search.rs` | `SearchEngine` — 以 `WalkParallel` + `grep-searcher` 執行平行搜尋 |
| `src/ext_scan.rs` | `ExtScanner` — 背景執行緒掃描目錄可用副檔名 |
| `src/theme.rs` | `Palette` 常數與 `apply_palette()` |

每一 frame 依序繪製三個面板：

```
draw_toolbar()     →  Panel::top      DIR 列 + SEARCH 列
draw_status_bar()  →  Panel::bottom   狀態文字 + 搜尋耗時
draw_results()     →  CentralPanel    虛擬化結果表格
```

所有耗時操作（搜尋、資料夾對話框、副檔名掃描）均在背景執行緒執行，透過 `std::sync::mpsc` channel 非阻塞地將結果回傳主執行緒，每 frame 統一 poll。

---

## 相依套件與授權

所有套件與資源均為開源，且**允許商業使用**。

| 套件 / 資源 | 版本 | 授權 | 用途 |
|---|---|---|---|
| [egui](https://github.com/emilk/egui) | 0.34 | MIT / Apache-2.0 | Immediate-mode GUI |
| [eframe](https://github.com/emilk/egui) | 0.34 | MIT / Apache-2.0 | 視窗 + wgpu 後端 |
| [egui_table](https://github.com/rerun-io/egui_table) | 0.8 | MIT / Apache-2.0 | 欄寬持久化 |
| [grep-regex](https://github.com/BurntSushi/ripgrep) | 0.1 | MIT / Unlicense | 正規表達式比對器 |
| [grep-searcher](https://github.com/BurntSushi/ripgrep) | 0.1 | MIT / Unlicense | 支援 mmap 的檔案搜尋器 |
| [ignore](https://github.com/BurntSushi/ripgrep) | 0.4 | MIT / Unlicense | 平行目錄走訪器 |
| [rfd](https://github.com/PolyMeilex/rfd) | 0.14 | MIT | 原生資料夾對話框 |
| [anyhow](https://github.com/dtolnay/anyhow) | 1 | MIT / Apache-2.0 | 錯誤處理 |
| [JetBrains Mono](https://www.jetbrains.com/lp/mono/) | — | SIL OFL 1.1 | 內嵌等寬字型 |

SIL OFL 1.1 允許將字型嵌入應用程式（含商業用途），唯一限制是不得單獨販售字型本身。

---

## 授權

MIT — 詳見 [LICENSE](LICENSE)。
