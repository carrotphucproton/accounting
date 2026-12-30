# WORKFLOW

Mọi phiên làm việc phải đọc trước: `AGENT_RULES.md`, `MODULE_CONTRACTS.md`, `WORKFLOW.md`, `STATUS.md`, `DECISIONS.md`, `IMPLEMENTATION_PLAN.md` và file architecture liên quan đến task.

## Tự quyết (không cần hỏi)
- Chi tiết cài đặt không ảnh hưởng đến kết quả nghiệp vụ hay dữ liệu: tên biến nội bộ, cách chia module, định dạng log nội bộ, chi tiết test, thứ tự xử lý không làm đổi output, cách đặt tên file tạm.
- Mọi quyết định tự chủ đều phải ghi một dòng vào `docs/agent/DECISIONS.md` (task id, ngày, quyết định, lý do ngắn).

## Phải hỏi Hanzo trước khi làm
- Nới bất kỳ luật an toàn nào trong `AGENT_RULES.md` hoặc architecture/06, 11, 12/13.
- Thêm thư viện/crate/npm package/process ngoài danh sách đã được duyệt (R-12).
- Đổi public contract trong `MODULE_CONTRACTS.md` hoặc shape kiểu đã chốt (R-23).
- Sửa/xóa/ghi đè test, đáp án, golden expectation hoặc `samples/expected_results.json` đã có (R-22).
- Quy tắc kế toán, thuế, pháp lý mới.
- Bất kỳ thay đổi nào có nguy cơ mất dữ liệu hoặc cần migration phá hủy.
- Khi tài liệu mâu thuẫn hoặc im lặng ở điểm ảnh hưởng kết quả/dữ liệu (AGENT_RULES mục Precedence).

## Cách hỏi
- Viết bằng tiếng Việt dễ hiểu, ngắn gọn, nêu rõ: hiện trạng, các lựa chọn, hậu quả của từng lựa chọn, và đề xuất của bạn kèm lý do.
- Không tự ý chọn phương án mặc định cho các việc phải hỏi; dừng công việc bị chặn và chờ trả lời.
- Khi được duyệt, ghi lại quyết định đó vào `DECISIONS.md`.

## Nhịp làm việc mỗi task
1. Đọc tài liệu và kiểm tra cây làm việc; xác định phạm vi đúng một task trong `IMPLEMENTATION_PLAN.md`.
2. Viết test trước cho tiêu chí nghiệm thu (R-21).
3. Làm việc trong phạm vi task; không kéo task sau vào.
4. Chạy đủ kiểm tra của task và TESTING_REQUIREMENTS (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `python3 scripts/check_deps.py`, frontend/fuzz nếu có).
5. Cập nhật `docs/agent/STATUS.md` (task xong, task kế, giới hạn còn nợ, việc chờ duyệt).
6. Cập nhật `docs/agent/DECISIONS.md` nếu có quyết định tự chủ.
7. Commit riêng cho task này, message ghi task id và những gì đã kiểm tra.
8. Báo cáo theo `DEFINITION_OF_DONE.md`, nêu rõ cái gì chưa làm được, rồi dừng.
