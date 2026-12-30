# Phase 0 Report — Validation (X-01..X-08)

Ngày chạy: 2026-12-30. Máy: Linux x86_64 (phucnx-B360M-D3H), Rust 1.101.0, calamine 0.41.0, rust_decimal 1.x, rust_xlsxwriter 0.90.2, ts-rs 11.1.0, openpyxl 3.1.5 oracle.
Phạm vi: chỉ code thử nghiệm trong `spikes/`, không viết code sản phẩm. Không sửa `samples/` hay `samples/expected_results.json`.

Bằng chứng thô: `spikes/evidence/` (dumps JSON, bảng so sánh openpyxl, output benchmark, kết quả guard). Cách chạy lại: `spikes/README.md`.

## Tổng hợp kết luận

| ID | Kết luận | Tóm tắt bằng chứng |
|---|---|---|
| X-01 | **PARTIAL** | Giá trị, formula text, cached/absent cache, number format, date detection khớp openpyxl trên 4 file `samples/` + 1 fixture biên. Không có Excel để đối chiếu và chỉ có 7 file mẫu tổng hợp (< 30 file thật). Serial 60 cần lớp ta tự xử lý (calamine trả 1900-02-29, openpyxl trả 1900-02-28); spec yêu cầu Invalid. |
| X-02 | **PASS kèm gap** | Calamine phát hiện sheet visibility (`SheetVisible`) và merged regions (`merge_cells_by_sheet_name`). Không có API cho hidden row/column; pass XML bù đọc được hidden row 17 và hidden col 3 của `edge_cases.xlsx`; dòng ẩn vẫn được đọc giá trị. Cần ADR cho pass XML này. |
| X-03 | **PARTIAL**: `.xls` PASS, `.xlsb` **BLOCKED** | `hoadon_A.xls` đọc đúng 1538 ô, 262 ô tiếng Việt, 255 ngày; giá trị bằng `hoadon_A.xlsx` (khác kiểu Int vs Float cho số nguyên, giá trị bằng nhau). Không có mẫu `.xlsb` trong `samples/` nên chưa kiểm được. |
| X-04 | **PASS cho 200k** | 200k×20: parse 2.65 s, dựng cột tối giản 0.52 s, tổng 3.25 s, peak RSS 394 MiB (ngưỡng 60 s / 1.5 GB) — **PASS**. Giới hạn hỗ trợ tạm thời: **200k dòng**. 1M×20 **chưa hỗ trợ**; số đo tham khảo: parse 9.23 s, dựng cột 1.27 s, peak RSS 1499.1 MiB, sát trần 1.5 GiB và chưa gồm persist. |
| X-05 | **PASS kèm gap** | Làm tròn half-even 15 chữ số có nghĩa rồi sang `Decimal`: 200,216 giá trị khác nhau (mẫu + biên) không lệch giá trị hiển thị; 9 giá trị >15 chữ số được làm tròn và đánh dấu precision; 2 giá trị ngoài miền Decimal (1e29, f64 max) bị từ chối rõ ràng. Giới hạn: rust_decimal không biểu diễn được toàn bộ miền f64. |
| X-06 | **PASS kèm gap** | ts-rs 11 sinh `Decision.ts` và `Page.ts` đúng camelCase (`rowsA`, `rowsB`, `expectedRowHashes`), số lớn (`total`) là `string`, không còn `bigint`; phân trang 200 dòng × 20 cột trên 200k dòng rồi serialize JSON: trung bình 0.179 ms, chậm nhất 0.325 ms (ngưỡng 200 ms). Gap: chưa đo qua IPC Tauri thật, sẽ đo lại ở P1.7. |
| X-07 | **PASS** | 11 file thù địch: 9 file bị guard chặn trước calamine, 2 file tới được calamine và đọc an toàn (xem bảng dưới); không panic/abort, peak RSS ≤ 3.5 MiB dưới `ulimit -v 1500000`. Chưa chạy fuzz 8 giờ (Phase 1/P1.5). |
| X-08 | **BLOCKED** | Không có Windows 10/11, VM hay installer trên máy Linux này; hoãn lại, bắt buộc PASS trước P6.2. |

## Chi tiết và bằng chứng

### X-01 — calamine values/formulas/formats/dates
- File kiểm: `samples/date_1904.xlsx`, `edge_cases.xlsx`, `hoadon_A.xlsx`, `soketoan_B.xlsx` và `spikes/fixtures/x01_extra.xlsx` (fixture tự sinh: formula có cache, formula không cache, serial 59/60/61, format `000000`, số 15/16 chữ số, bool, lỗi công thức, chuỗi bắt đầu bằng `=`).
- So sánh: `spikes/compare_x01.py` → `spikes/evidence/x01_openpyxl_compare.json`. Kết quả: 0 mismatch giá trị/formula/number format/1904 date trên `date_1904`, `hoadon_A`, `soketoan_B`. `edge_cases`/`x01_extra` chỉ lệch:
  - serial 60: calamine `DateTime(1900-02-29)`, openpyxl `1900-02-28` — đã biết trước, spec yêu cầu Invalid; lớp đọc phải kiểm tra raw serial 60.
  - lỗi công thức: calamine `Error(NA)` vs openpyxl chuỗi `#N/A` (tương đương ngữ nghĩa).
- Formula cached/absent: B2 (`=1+1`, `<v>2</v>`) → calamine trả Float 2 + formula; B3 (`=2+2`, `<v/>`) → ô Empty + formula (phân biệt được bằng sự hiện diện formula và giá trị rỗng). Cached string (`=A1&"!"`) trả String `case!`. Cached error trả `Error(NA)`.
- Number format: `000000` trên ô số 7 và `dd/mm/yyyy` đọc đúng; `worksheet_style()` chỉ có cho XLSX (đúng như ADR-03).
- Date 1904: `has_1904_epoch() == true`, serial 44623 → 2026-03-04 khớp openpyxl.
- Chuyển serial ngày từ số serial gốc: spike `x01_serial.rs` tự tính ngày (1900 và 1904) và có test cho 59, 60, 61: `59 → 1900-02-28`, `60 → Invalid`, `61 → 1900-03-01` (+ test 1 → 1900-01-01, 1904 epoch 0 → 1904-01-01, 44623 → 2026-03-04, 46063 → 2026-02-10, phần lẻ). Kết quả `cargo test --bin x01_serial`: 7 passed. Bằng chứng: `spikes/evidence/x01_serial.txt`.
- Giới hạn: không có Excel cài sẵn; mẫu thật còn ít → tối đa PARTIAL theo chốt của bạn. Không kết luận thay openpyxl cho toàn bộ định dạng hiếm.

### X-02 — hidden rows/columns, sheet visibility, merged regions
- `spikes/evidence/x02_edge_cases.json` (từ `x02_meta`):
  - sheets: `Dinh_dang` Visible, `Sheet_an` Hidden — calamine API trả đúng.
  - merged: `Dinh_dang!A1:C1` — calamine `merge_cells_by_sheet_name` trả đúng.
  - hidden rows/cols: calamine 0.41 không expose API; pass XML (`xl/worksheets/sheetN.xml` qua `quick-xml`) bắt đúng `hidden_rows=[17]`, `hidden_cols=[3]`.
  - dòng ẩn 17 vẫn đọc được giá trị (`dòng ẩn`, `vẫn phải được đọc`).
- Gap: hidden row/col chỉ xử lý được cho OOXML bằng pass XML riêng; chưa kiểm `.xls`/`.xlsb`; mapping sheet name → sheetN.xml cần đọc workbook.xml + rels cẩn thận hơn spike.

### X-03 — .xls và .xlsb
- `.xls`: `spikes/evidence/dumps/hoadon_A.xls.json` so với `hoadon_A.xlsx.json`: cùng 1538 ô, 262 chuỗi tiếng Việt, 255 DateTime; 145 ô khác kind `Int` vs `Float` nhưng cùng giá trị số. `has_1904_epoch()` hoạt động.
- `.xlsb`: **BLOCKED** — không có mẫu `.xlsb` trong `samples/`; không tạo được `.xlsb` đáng tin cậy trên máy này. Cần bổ sung mẫu trước khi chốt ADR-03/Phase 1.

### X-04 — thời gian và bộ nhớ
- `spikes/evidence/x04_200k.txt`:
  `rows=200001 cols=20 cells=4000020 parse_ms=2654 build_ms=523 total_ms=3178`, peak RSS 403,668 KB ≈ 394.2 MiB.
- `spikes/evidence/x04_1m.txt` (file sinh bằng `gen_1m`, 86 MB) — **đo tham khảo, chưa hỗ trợ**:
  `rows=1000001 cols=20 cells=20000020 parse_ms=9231 build_ms=1274 total_ms=10507`, peak RSS 1,535,072 KB ≈ 1499.1 MiB.
- Cột dựng kiểu tối giản: infer kiểu theo cột, Text interner (HashMap) + Int/Money(Decimal). Chưa gồm copy/guard, SQLite persist, audit.
- Kết luận: **chỉ 200k×20 được PASS**. Giới hạn hỗ trợ tạm thời là **200k dòng**; 1M×20 chưa hỗ trợ và số đo không được dùng để tuyên bố đạt.

### X-05 — f64 → Decimal
- `spikes/evidence/x05_decimal.txt`: `summary: ok=200216 precision_flagged=9 out_of_range=2 mismatch=0`.
- Quy tắc: format `{:.14e}` (15 chữ số có nghĩa, half-even; kiểm tra tie: 2.5→2, 3.5→4, 1.25→1.2), cắt số 0 thừa, parse `Decimal::from_scientific`, normalize.
- 0.30000000000000004 → 0.3; 1234567890123456 → 1234567890123460 (cần cờ Precision cho định danh/số nguyên ≥16 chữ số).
- Gap: `Decimal` không biểu diễn được giá trị ≥ ~7.9e28 hoặc scale >28 (1e29, f64 max) → phải trả lỗi/cờ rõ ràng, không tự cắt; corpus tiền thực tế nằm dưới ngưỡng này.

### X-06 — IPC type generation và paging latency
- **PASS kèm gap**.
- `spikes/evidence/x06_ipc.txt` và `spikes/evidence/generated/Decision.ts`, `Page.ts`.
- ts-rs 11: `#[ts(rename_all = "camelCase")]` sinh đúng `rowsA`, `rowsB`, `expectedRowHashes`, `reason: string | null`; `Page<T>` sinh `nextCursor`, `total: string` (đã đổi `u64` → string, không còn `bigint`).
- Paging: 200k dòng, 20 cột, page 200 dòng, serialize JSON 100 lần: avg 179 µs, worst 325 µs (< 200 ms).
- Gap: mới đo serialize in-memory, chưa đo qua IPC Tauri thật (chưa có app) và chưa kiểm schema drift CI; đo lại ở P1.7.

### X-07 — hostile corpus
- File kiểm: `samples/broken_not_excel.xlsx`, `samples/broken_truncated.xlsx` + 9 file sinh trong `spikes/fixtures/hostile/` (empty, wrong_magic, truncated, encrypted, zip_bomb, huge_dimension, deep_xml, deep_xml_stored, deep_xml_entropy).
- `spikes/evidence/x07_hostile.txt`, phân loại rõ file bị guard chặn hay đã tới calamine:

| File | Kết quả guard | Có tới calamine? | Kết quả |
|---|---|---|---|
| `samples/broken_not_excel.xlsx` | REJECT `ING-2002` (bad magic) | Không | — |
| `samples/broken_truncated.xlsx` | REJECT `ING-2005` (zip EOCD) | Không | — |
| `hostile/empty.xlsx` | REJECT `ING-2001` (empty file) | Không | — |
| `hostile/wrong_magic.xlsx` | REJECT `ING-2002` (bad magic) | Không | — |
| `hostile/truncated.xlsx` | REJECT `ING-2005` (zip EOCD) | Không | — |
| `hostile/encrypted.xlsx` | REJECT `ING-2003` (encrypted entry) | Không | — |
| `hostile/zip_bomb.xlsx` | REJECT `ING-2004` (ratio 60,000,213 / 58,518) | Không | — |
| `hostile/deep_xml.xlsx` | REJECT `ING-2004` (ratio 1,400,110 / 1,769) | Không | — |
| `hostile/deep_xml_stored.xlsx` | REJECT `ING-2004` (ratio 140,110 / 288) | Không | — |
| `hostile/huge_dimension.xlsx` | ACCEPT | Có | parse OK cells=4 (calamine không cấp phát theo dimension) |
| `hostile/deep_xml_entropy.xlsx` | ACCEPT | Có | parse OK cells=0 (XML lồng sâu 5k tầng) |

- Không panic/abort; peak RSS ≤ 3.5 MiB dưới `ulimit -v 1500000`.
- Gap: guard limits là giá trị chọn trong spike (ratio 100, 500 MB uncompressed, 10k entry, 200 MB file) nay đưa vào ADR-14 chờ chốt; chưa fuzz 8 giờ; cần test thêm file thật lớn/hostile từ field.

### X-08 — offline install Windows 10/11
- **BLOCKED**: máy hiện tại là Linux, không có Windows 10/11/VM/installer. Không tuyên bố đạt/không đạt. Điều kiện hoàn thành: chạy trên VM/CI Windows 10 và 11 sạch, cắt mạng, cài từ USB/LAN, app khởi động không cần WebView2 online; phải PASS trước P6.2.

## Tài liệu đã sửa trong Phase 0
- Chuyển `accounting-blueprint-docs/docs/` → `docs/`; xóa bản trùng `AGENT_RULES.md`, `MODULE_CONTRACTS.md` ở gốc (diff identical, đã xác nhận trước khi xóa).
- `docs/architecture/09-task-execution.md`: sửa `ADR-09` → `ADR-10` (single process).
- `docs/agent/AGENT_RULES.md`: bổ sung ngoại lệ R-05 cho xuất Excel (chuyển qua f64, đọc lại đúng Decimal gốc, ≤15 chữ số; nếu không thì ghi text; không tính toán bằng f64).
- Báo cáo này: `docs/phase0-report.md`.

## ADR đã cập nhật / thêm mới
- `docs/architecture/15-architecture-decisions.md`:
  - **ADR-02**: ghi X-08 BLOCKED, điều kiện PASS trước P6.2.
  - **ADR-03**: ghi X-01 PARTIAL, serial 60 tự xử lý, X-02 PASS kèm gap (hidden row/col qua ADR-14), X-03 `.xls` PASS / `.xlsb` BLOCKED.
  - **ADR-04**: ghi X-04 chỉ PASS cho 200k; giới hạn hỗ trợ tạm thời 200k dòng; 1M chưa hỗ trợ.
  - **ADR-05**: thêm ngoại lệ R-05 cho xuất Excel.
  - **ADR-13 (mới)**: IPC type generation bằng ts-rs; u64/số lớn dạng string, không `bigint`; kiểm tra drift CI.
  - **ADR-14 (mới)**: OOXML metadata pass (hidden rows/cols) bằng ZIP + streaming XML, kèm giới hạn guard ban đầu.
  - ADR-10 giữ nguyên Proposed chờ fuzz 8 giờ ở P1.5.

## Việc chưa làm / giới hạn
- Không chạy Excel thật (không có cài đặt), không đủ 30+ file thật → X-01 chỉ PARTIAL.
- Không có mẫu `.xlsb` → X-03 `.xlsb` BLOCKED.
- X-08 BLOCKED.
- Chưa chạy fuzz 8 giờ, chưa test kill/crash recovery, chưa test Tauri IPC thật.
- Không sửa `samples/` hoặc đáp án.
- P1.7 cần đo lại độ trễ qua IPC Tauri thật; P1.5 cần fuzz 8 giờ; P6.2 cần PASS X-08.
