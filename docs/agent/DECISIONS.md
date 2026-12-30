# DECISIONS

Chỉ ghi các quyết định tự chủ không ảnh hưởng kết quả nghiệp vụ hay dữ liệu (xem `WORKFLOW.md`). Quyết định cần Hanzo duyệt ghi ở nơi khác (ADR/STATUS).

| Ngày | Task | Quyết định | Lý do |
|---|---|---|---|
| 2026-12-30 | Phase 0 | Chuyển docs về `docs/`, xóa bản trùng identically ở gốc | Đã được Hanzo yêu cầu |
| 2026-12-30 | Phase 0 | Dùng openpyxl làm oracle; fixture biên tự sinh trong `spikes/fixtures` | Không có Excel; giữ scope Phase 0 |
| 2026-12-30 | P1.2 | `uuid` cho kiểu `Uuid` theo architecture/04; `serde_json` chỉ dev-dep | Đã được duyệt |
| 2026-12-30 | P1.2 | Hash Project dùng SHA-256 với các phần length-prefix (`acc-model:project:v1`) | Ổn định, không phụ thuộc thứ tự field |
| 2026-12-30 | P1.3 | Chunk lưu `postcard` rồi nén `zstd`, checksum SHA-256 của raw bytes | Dễ verify, phát hiện sửa blob/checksum |
| 2026-12-30 | P1.3 | Migration dùng `PRAGMA user_version`; backup bằng `VACUUM INTO` | Đơn giản, an toàn với WAL |
| 2026-12-30 | P1.3b | Lock bằng OS file lock trên `project.db.lock` | Tự nhả khi process chết, tránh lock stale |
| 2026-12-30 | P1.3b | Fallback read-only bằng `PRAGMA query_only=ON` + cờ `read_only` | Tránh lỗi mở read-only với WAL |
| 2026-12-30 | P1.3b | Thêm bảng `audit_head` và schema v2 | Phát hiện xóa/sửa event cuối |
| 2026-12-30 | P1.4 | Task id dùng UUID v4; job worker đơn; state task lưu chuỗi snake_case | Đơn giản, đúng mô tả architecture/09 |
| 2026-12-30 | P1.4 | Lỗi task lưu dạng mã lỗi (`INT-9001`, `RES-6002`...) | Đủ cho UI/verify P1.4, có thể mở rộng sau |
| 2026-12-30 | P1.5 | Copy vào `sources/.incoming-<pid>.tmp` rồi rename theo sha256 | Không bao giờ mở file gốc quyền ghi |
| 2026-12-30 | P1.5 | Bỏ ô `RawValue::Empty` không có formula khỏi RawCell | Khớp openpyxl và tránh ô rỗng vô nghĩa |
| 2026-12-30 | P1.5 | `.xlsb` trả `ING-2002` unsupported | X-03 BLOCKED, không tuyên bố hỗ trợ khi chưa có mẫu |
| 2026-12-30 | P1.5 | Dùng `ING-2006` cho cancelled | Tách biệt hủy với lỗi file |
| 2026-12-30 | P1.5 | Panic hook in vị trí + "message redacted" | Không để dữ liệu ô/header/path lọt stderr |
