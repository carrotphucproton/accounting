# STATUS

Cập nhật: 2026-12-30.

## Đã xong
| Task | Nội dung | Commit |
|---|---|---|
| Phase 0 | X-01..X-08, báo cáo `docs/phase0-report.md`, ADR-02/03/04/05 + ADR-13/14 | `b546075` (cùng P1.1) |
| P1.1 | Workspace, CI, lint, check_deps.py | `b546075` |
| P1.2 | acc-model types, lỗi, outcome, constructor invariant | `0aebc34`, `9b555b8`, `fb49cc4` |
| P1.3 | acc-store schema v1, migrations, audit chain, chunk checksum | `4f5f1b8` |
| P1.3b | Lock file, verify khi mở, read-only fallback, audit head | `83d3db5` |
| P1.4 | Task orchestrator + logging, panic hook an toàn (P1.5) | `4946dba` |
| P1.5 | File guard, streaming reader XLSX/XLS, hidden metadata pass, fuzz targets | `cc0c09d` |

## Task kế
- **P1.5b**: write API ép mọi thay đổi dữ liệu kèm audit event ở mức kiểu (không dựa vào quy ước); cần compile-fail test không có audit. Sau đó mới P1.6.

## Giới hạn còn nợ (gom từ các báo cáo)
- Phase 0:
  - X-01 chỉ PARTIAL: chưa đối chiếu bằng Excel thật, chưa đủ 30 file thật.
  - X-03 `.xlsb` BLOCKED (không có mẫu); reader trả ING-2002 unsupported.
  - X-08 BLOCKED: phải PASS trên Windows 10/11 offline trước P6.2.
  - MVP tạm giới hạn 200k dòng; 1M dòng chưa hỗ trợ.
  - `rust_decimal` không biểu diễn giá trị ngoài miền ~7.9e28 / scale >28; phải trả lỗi/cờ.
- Model (P1.2):
  - `NormSpec`, `Proof`, `TaskKind`, `InvalidReason`, `Signal`, `Location`... là shape tạm, chốt ở P2/P3 (đã ghi trong architecture/04).
- Store (P1.3/P1.3b):
  - `ProjectStore` trait `load_view`/`page` chưa làm (P1.6).
  - Backup hiện chỉ DB migration bằng `VACUUM INTO`, chưa gồm `sources/`, chưa có restore test (P5.2).
  - Audit event chưa có enum `AuditEvent` đầy đủ (P1.6); lỗi chỉ lưu URL/code ngắn.
  - Chưa có cơ chế ép audit ở mức kiểu (đang chờ P1.5b); audit chỉ là tamper-evident, không chống giả mạo khi kẻ tấn công ghi được file.
- Orchestrator/logging (P1.4):
  - Progress chỉ log, chưa lưu metrics vào task row; event `task://progress` chưa có (P1.7).
  - Cancel task trong queue không bị xóa khỏi queue; chỉ bị đánh dấu khi tới lượt.
  - Chưa rotation retention 14 ngày, chưa có diagnostic report.
  - Task error chỉ lưu mã lỗi, chưa message_key/params.
- Ingest (P1.5):
  - Hidden rows/cols chỉ có cho OOXML; `.xls` không có.
  - `.xls` đọc bằng range calamine trong bộ nhớ, không streaming cell.
  - Formula thiếu cache mới dừng ở `CachedState::Absent`; chuyển thành `Invalid(NoCachedValue)` ở bước normalize/P1.6.
  - Guard chưa kiểm password OLE của `.xls`, chưa có giới hạn số sheet.
  - Test `large_200k` giữ toàn bộ RawCell trong bộ nhớ test và mất ~2 phút.
  - Chưa test IPC Tauri thật (P1.7); fuzz mới chạy 10 phút, chưa nightly 8 giờ.

## Việc đang chờ Hanzo
- Xác nhận chính thức ADR-13 (ts-rs) và ADR-14 (OOXML metadata pass + guard limits) đang ở trạng thái Proposed.
- Cung cấp mẫu `.xlsb` (nếu muốn hỗ trợ) và môi trường Windows 10/11 cho X-08.
- Cung cấp ≥30 file thật đã ẩn danh cho kiểm chứng X-01/reader và golden sets.
