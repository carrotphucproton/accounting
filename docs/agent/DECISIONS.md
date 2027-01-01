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
| 2026-12-30 | P1.5 fix | Guard copy nguồn vào `.incoming-<pid>-<n>.tmp`, mọi kiểm tra trên bản copy rồi rename theo sha256; lỗi xoá temp | Không chạm file gốc, không để rác trong `sources/` |
| 2026-12-30 | P1.5 fix | Preflight EOCD ZIP trước `ZipArchive::new`; giới hạn entry/tổng/ratio nhân chéo; `max_sheets` mặc định 1000 | Chặn zip bomb/central directory khổng lồ trước khi cấp phát |
| 2026-12-30 | P1.5 fix | `WorkbookMeta` map tên sheet → rel target (unescape XML), không fallback `sheet{index}.xml` | Tên sheet có `&`/`<` và thứ tự rel khác index vẫn đúng, không đọc nhầm sheet |
| 2026-12-30 | P1.5 fix | Reader verify lại sha256 file stored trước khi đọc | Phát hiện copy bị sửa sau guard |
| 2026-12-30 | P1.5 fix | `.xls` thiếu hidden/styles trả `CapabilityWarning` `ING-W001`/`ING-W002` trong `ParseReport.warnings` | Minh bạch giới hạn thay vì im lặng |
| 2026-12-30 | P1.5 fix | Giới hạn hidden cols/rows và trả `ING-2004` khi vượt | Chặn XML khai báo hidden range khổng lồ |
| 2026-12-30 | P1.5 fix | Hash SHA-256 streaming bằng `Sha256Hasher` | Không nạp cả file lớn vào bộ nhớ |
| 2026-12-30 | P1.5 fix | Ghi nhận `f64` không giữ số nguyên 17 chữ số; fixture `x03_precision.xlsx` | Chuyển quyết định xử lý precision cho P1.6/P2.1, không che giấu |
| 2026-12-30 | P1.5 | Kiểm tra độc lập kết luận P1.5 ĐẠT tại `ed6ba1a`; sửa câu chữ lỗi ZIP ≥65535 entry | Tránh gây hiểu nhầm là ZIP64 bị cấm hoàn toàn; mã `ING-2004` đúng |
| 2026-12-30 | P1.5b | `ProjectStore::write` bắt buộc tham số `AuditEntry`; audit được append trong cùng transaction, closure chỉ nhận `Tx` sau khi đã có event | Ép audit ở mức kiểu, không thể ghi thiếu audit nếu không sửa chữ ký |
| 2026-12-30 | P1.5b | `upsert_task`/`interrupt_running_tasks` là miễn audit tường minh cho bảng `task` | Trạng thái vận hành không phải dữ liệu kế toán; tránh nhiễu audit, vẫn chỉ sửa đúng bảng `task` |
| 2026-12-30 | P1.5b | Migration và file lock miễn audit | Migration chạy trước khi bảng audit tồn tại và đã có backup; lock là phối hợp filesystem |
| 2026-12-30 | P1.5b | Cập nhật các call site test/`kill_writer` sang `AuditEntry` | Thay đổi hợp đồng write API được yêu cầu bởi P1.5b; test chỉ bổ sung audit, không nới điều kiện assert |
| 2026-12-30 | P1.6 | Chuyển `RawSheet`/`RawCell`/`SheetMeta`/`SheetVisibility` vào `acc-model` | `acc-engine` chỉ được phụ thuộc `acc-model` theo R-10 |
| 2026-12-30 | P1.6 | Thêm `row_classes: Vec<RowClass>` vào `Dataset`, `TableSpec`, `DatasetView`, `PageReq`/`Page`, `DatasetRow` | Cần cho row accounting, lưu row_record và paging dataset |
| 2026-12-30 | P1.6 | `base_hash` là hash nội dung dataset (cột, giá trị typed, row classes, sparse metadata) | Kiểm tra toàn vẹn khi mở lại, không phụ thuộc thứ tự input |
| 2026-12-30 | P1.6 | Chunk 4096 dòng theo cột, serialize JSON rồi dùng `column_chunk` checksum/zstd hiện có; lưu `row_record` cho từng row | Tái dùng schema v2, không cần migration mới |
| 2026-12-30 | P1.6 | `save_dataset` chèn worksheet placeholder nếu thiếu (file_id NULL) | FK schema hiện có; registry nguồn đầy đủ ở P1.7 |
| 2026-12-30 | P1.6 | `load_view` hỗ trợ base revision 0; revision khác trả lỗi encoding | Patch/revision làm ở P4, không giả vờ hỗ trợ |
| 2026-12-30 | P1.6 | `AuditEvent` enum 16 loại ở `acc-model`, thêm `write_event` | Đủ kiểu audit theo architecture/08, vẫn giữ `AuditEntry` cho metadata |
| 2026-12-30 | P1.6 | Header proposal chọn dòng text ≥2 ô đầu tiên; total row theo từ khóa Tổng/Tong/Total; `TableSpec.date_1904` do caller xác nhận | Heuristic tối thiểu, ghi rõ giới hạn để cải thiện khi có fixture thực |
| 2026-12-30 | P1.6 fix | Lưu `column_order` trong `dataset.spec` JSON và load theo thứ tự này | Giữ đúng thứ tự cột theo TableSpec, tránh hash mismatch khi spec đảo cột |
| 2026-12-30 | P1.6 fix | Thêm `CellMetadata.invalid: Option<InvalidReason>`; build_dataset gán lý do khi conversion fail | Không để ngày invalid giống ô trống; P2.1 dùng lại lý do |
| 2026-12-30 | P1.6 fix | Nhận diện total row chỉ khớp chính xác từ khóa Tổng/Tổng cộng/Total/Tong/Tong cong | Tránh bắt nhầm tên công ty như "Tổng công ty ABC" |
| 2026-12-30 | P1.7 | Dùng Tauri 2 + `tauri-plugin-dialog`, frontend HTML/JS tĩnh cho thin slice | ADR-02 đã chọn Tauri 2; UI React đầy đủ để P6.1 |
| 2026-12-30 | P1.7 | Ticket file nằm trong memory của `Desktop`, map ticket → path, bị xóa sau khi dùng | Mọi input từ UI vẫn là ticket, không nhận raw path; chống dùng lại ticket |
| 2026-12-30 | P1.7 | IPC DTO dùng camelCase + `deny_unknown_fields`; `PageDto.total` là string; lỗi map sang `IpcError` | Theo ADR-13 và MODULE_CONTRACTS section 6 |
| 2026-12-30 | P1.7 | `import_start`/`import_confirm` thin slice chạy đồng bộ, tạo task id tạm trong session | Có E2E chức năng sớm; nối TaskOrchestrator/event thật ở P1.7 tiếp theo hoặc P6 |
| 2026-12-30 | P1.7 | Thêm dependency `chrono` cho acc-app (timestamp audit) và `tempfile` dev-dep cho acc-desktop | Đã có trong danh sách thư viện đã duyệt; thời gian chỉ dùng ở application layer |
| 2026-12-30 | P1.7 fix | `import_confirm` chỉ ghi một audit event `ImportCommitted`; không ghi thêm `SchemaConfirmed` | Một thao tác confirm = một event lưu dataset + source hash; `SchemaConfirmed` để dành cho luồng xác nhận schema riêng |
| 2026-12-30 | P1.7 fix | `import_start` kiểm tra tất cả ticket trước, chỉ xóa ticket và gộp source khi toàn bộ file import thành công | Lỗi file thứ k không để source dở dang và không mất ticket để thử lại |
| 2026-12-30 | P1.7 fix | `sheet_preview` đọc từ cache `(row,col)` đã sắp trong session, cắt theo offset/limit | Không dựng lại toàn bộ danh sách mỗi lần preview |
| 2026-12-30 | P1.7 fix | `import_confirm` validate `DatasetId` chưa tồn tại thay vì sinh lại id | Giữ contract `TableSpec`/`import_confirm` hiện tại, chặn ghi đè dataset |
| 2026-12-30 | P1.7 fix | CSP strict (`default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:`) và capability chỉ `core:default` + `dialog:allow-open` | Giảm bề mặt WebView; chỉ mở dialog chọn file |
| 2026-12-30 | P1.7 fix | Nested inputs (`Region`, `ColumnSpec`, `NormSpec`, `TableSpec`) đều `deny_unknown_fields` | Mọi field lạ trong IPC bị từ chối |
| 2026-12-30 | P2.1 | Dùng bảng NFC tự sinh cho dải Latin/Vietnamese thay vì thêm crate `unicode-normalization` | Không thêm dependency chưa duyệt; T12 pass; ghi gap cho ký tự ngoài dải |
| 2026-12-30 | P2.1 | Số f64 làm tròn 15 chữ số có nghĩa bằng `format!("{:.14e}")` + `Decimal::from_scientific` | Khớp quy tắc Excel 15 chữ số, 0.1+0.2 equal 0.3 |
| 2026-12-30 | P2.1 | Giá trị |n| ≥ 1e15 hoặc vòng lặp precision trả `Invalid(PrecisionLost)` | Không tin dữ liệu vượt 15 chữ số (T04) |
| 2026-12-30 | P2.1 fix | NFC sắp/ghép bù mọi hoán vị dấu combining (tối đa 4) trước khi tra bảng precomposed | Đáp ứng thứ tự dấu khác nhau và chuỗi tiếng Việt viết rời |
| 2026-12-30 | P2.1 fix | Profile code/strip zeros xử lý trước detect date/separator; Number→Code; `d/M/yy`; check 1e15 sau làm tròn | Tránh lỗi phân loại và precision sau rounding |
| 2026-12-30 | P2.2 | Rule engine dùng `Rule` trait + `BuiltinRule` enum; `RuleSet` map config theo RuleId; thứ tự topo theo depends_on rồi priority/id; phát hiện trùng id/thiếu phụ thuộc/chu trình | Đủ 15 rule, dễ thêm rule P2.3; lỗi cấu trúc trả VAL-3003/VAL-3004 |
| 2026-12-30 | P2.2 | Rule thiếu cấu hình cột cho Q-TAXID-SHAPE/Q-DUP-KEY/Q-NAME-VARIANT/Q-TOTAL-MISMATCH/Q-OUTLIER-MAD thì bỏ qua thay vì báo lỗi | Default builtin set sạch trên dataset không liên quan |
| 2026-12-30 | P2.2 | Q-SCHEMA-DIFF trả Skipped; Q-OUTLIER-MAD ngưỡng 3*MAD xấp xỉ; Q-ZERO-LOST-RISK dựa sparse metadata | Ghi rõ giới hạn, bổ sung P2.3/khi có bảng so sánh |

| 2026-12-30 | P2.2 fix | Cancellation kiểm định kỳ mỗi 4096 dòng trong vòng lặp row và trả `RES-6001` | Dataset lớn không bị treo khi người dùng hủy |
| 2026-12-30 | P2.3 | Thêm crate `regex = "1"` (và `serde`, `serde_json`) cho acc-engine sau khi Hanzo duyệt; operator regex giới hạn pattern 512 byte | Architecture/07 yêu cầu regex tuyến tính; đã có trong lock, đã được duyệt |
| 2026-12-30 | P2.3 | User rule JSON phải có dạng `{ "rules": [...] }`, `id` bắt đầu `U-`, version ≥ 1; operator đóng, unknown fields bị từ chối | Đúng architecture/07, fuzz an toàn, không script/SQL |
| 2026-12-30 | P2.3 | `suggest` chỉ sinh đề xuất trim deterministic cho finding Q-SPACE/u.assert một ô; typo/NFC/date để sau | Không gợi ý khi chưa đủ bằng chứng; suggestion không mutate dữ liệu |
| 2026-12-30 | P2.3 fix | `unique` so sánh bằng key chuẩn hoá; `depends_on` trỏ rule không tồn tại trả `VAL-3004`; field condition không hợp lệ theo operator bị từ chối; `suggest` dùng map RowId dựng một lần | Tránh trùng giả do scale Decimal, phát hiện phụ thuộc thiếu và tránh O(n*m) |
| 2026-12-30 | P3.1 | Oracle reconciler test-only đặt ở `acc-engine/tests/common/reference.rs`, O(n*m), độc lập với engine production | P3.4 dùng differential; không có code production nào import oracle |
| 2026-12-30 | P3.1 fix | Oracle chỉ khởi tạo outcome theo đúng phía input, có helper kiểm tra đủ/set RowId; Money key gồm cả currency; contradiction chỉ gom component từ identity pair 1:1 | Bắt lỗi lệch key giữa A/B và tránh gộp tiền tệ khác nhau |
| 2026-12-30 | P3.1 fix | Oracle CHƯA kiểm guard-key collision (chỉ dùng key pass), chưa có group stage, fuzzy, run group; contradiction hiện chỉ từ pair 1:1 identity, chưa thay thế guard-key collision của engine | Giới hạn test-only; engine production P3.4/P3.5 phải tự cài guard key và contradiction đầy đủ, differential cần bổ sung case |
| 2026-12-30 | P3.2 | ReconConfig/ValidConfig/MappingProposal tạm định nghĩa trong acc-model; `validate_config` là đường duy nhất tạo `ValidConfig`; mapping similarity tự viết Levenshtein thay vì thêm `strsim` | Chưa thêm crate ngoài danh sách duyệt; đủ T16; Group/Fuzzy shape sẽ chốt ở P3.5/P3.6 |
| 2026-12-30 | P3.2 fix | Default autoConfirm chỉ cho identity Exact/Composite profile strict (hoặc None); Normalized phải khai báo profile hợp lệ; tolerance chỉ cho cột số, toleranceDays chỉ cho cột ngày | Tránh auto-confirm ngoài ý muốn và cấu hình tolerance vô nghĩa |
| 2026-12-30 | P3.3 | `validate_run` viết độc lập với engine, trả danh sách vi phạm theo `InvariantId`; chưa kiểm guard-key/flag/permutation vì engine và oracle chưa có | Đặt baseline trước P3.4; các invariant còn lại sẽ bổ sung khi engine có guard key/decision |
| 2026-12-30 | P3.3 fix | I4 xác định trùng group theo `(side, RowId)`; I5 compare kiểm tất cả thành viên group; I3/unparseable chỉ tính RowClass::Data | Tránh báo trùng giả giữa A/B và bỏ sót thành viên group; header/total không làm sai conservation |
| 2026-12-30 | P3.4 | `reconcile` chỉ chạy exact/composite/normalized trong P3.4; group/fuzzy để P3.5/P3.6; guard key xấp xỉ lower/strip punctuation/leading zeros, chưa tone-fold | Differential với oracle khớp 200 case exact; ghi rõ gap trước group/fuzzy |
| 2026-12-30 | P3.4 fix | Guard key tính theo từng pass; guard collision đánh Ambiguous+lock toàn bộ dòng cùng guard key hai phía (kể cả Invalid), lọc bỏ group cũ bị demote | Đúng guard collision của architecture/06; pass key khác nhau không dùng chung guard map |
| 2026-12-30 | P3.4 fix | Contradiction identity pass khác có key đủ hai phía nhưng khác giá trị CHƯA kiểm trong P3.4, để P3.5 cùng group/contradiction đầy đủ | Ghi rõ gap; hiện chỉ contradiction pair 1:1 giữa các pass |
| 2026-12-30 | P3.5 | Group stage dùng guard key của `group.keys`; strict key khác nhau trong cùng guard group -> Ambiguous (T23); sum dùng numeric compare đầu tiên với `group.tolerance`; contradiction identity pass khác key khác -> chặn auto-confirm | Đáp ứng T11/T23/T24; ghi gap flags/fuzzy |
| 2026-12-30 | P3.5b | Run group dùng `RunDelta` + `apply_cross_check`; DoubleClaim đưa group/outcomes về PendingReview/NeedsReview; `validate_run_group` kiểm I11 | Đáp ứng T27; chưa lưu store/flag riêng, ghi gap |
| 2026-12-30 | P3.6 | Fuzzy dùng Levenshtein chuẩn hoá + bonus AmountEqual, block theo cột hoặc prefix 3 ký tự; candidate chỉ Potential, không tạo MatchGroup; block >25M cặp ghi diagnostic và bỏ qua | Đáp ứng "never confirms"; chưa có Jaro-Winkler/date window/NotSearched flag, ghi gap |
| 2026-12-30 | P3.7 | Golden gate tạm dùng bộ synthetic curated; perf smoke 20k dòng debug, chưa có golden thật/200k release | Ghi rõ gap; không tuyên bố đạt MVP golden/perf khi chưa có dữ liệu thật |
| 2026-12-30 | P3.7 fix | Golden gate kiểm auto-confirmed bằng chính input view/config từng case: guard/pass uniqueness, compare tolerance, outcomes; thêm case bất đối xứng | Tránh assertion dùng dataset cố định không liên quan; chưa có golden thật, ngưỡng 200k để P5/P6 đo |
| 2026-12-30 | P4.1 | Patch engine dùng `RowClass::Excluded` cho ExcludeRow; inverse SetCell text giữ exact normalized, precondition bằng hash normalized cell/row; all-or-nothing trên clone | Đáp ứng T19; chưa integrate store/audit/redo stack, ghi gap |
| 2026-12-30 | P4.1 fix | Inverse SetCell dùng `SetCellExact` với `Normalized` nguyên vẹn; ExcludeRow chỉ Data; patch rỗng trả PAT-4001; hash inverse tính từ value thực sau set | Tránh mất precision f64/i32 và tránh exclude row không phải Data |
| 2026-12-30 | P4.1 fix 2 | `set_value` coi Missing/MissingValue là xoá ô (None) cho mọi kiểu cột; inverse SetCellExact khôi phục ô rỗng chính xác | Sửa lỗi undo trên ô ban đầu rỗng trả PAT-4001 |
| 2026-12-30 | P4.2 | Decision API trả RunDelta + helper apply_decision_to_run; Confirm Conflict giữ Conflict qua MatchGroup::outcome UserConfirmed+diffs; rejection hash key+compare | Đáp ứng transition table/T26; chưa persist decision/audit, ghi gap |
| 2026-12-30 | P4.2 fix | Reject/Unmatch được phép trên auto-confirmed; rejection hash được reconcile kiểm với mọi pass; manual proof Origin::User; chưa có source reference trong Rejection | Đáp ứng reject mọi trạng thái đã ghép và T26 với nhiều pass; source ref để P5 |
| 2026-12-31 | P5.1 | Export model tạm định nghĩa trong `acc-export` theo contract `plan`/`write_verified`; Text/Code luôn ghi string; Number/Decimal/Money >15 chữ số có nghĩa ghi text; Date/DateTime ghi ISO text; quá 1.048.575 dòng báo EXP-7003 thay vì split | Đáp ứng T22 và an toàn dữ liệu; reread verification/atomic/split để P5.2 |
| 2026-12-31 | P5.1 fix | Tên sheet validate theo Excel/UTF-16 và unique lowercase; Invalid ghi marker `[invalid]` kèm loss tọa độ; text limit đếm UTF-16 code unit | Bảo đảm workbook mở được và không âm thầm mất/mờ dữ liệu Invalid |
| 2026-12-31 | P5.2 | `write_verified` dùng temp sibling + calamine verify + atomic rename; chặn source path/hash qua options; split sheet theo 1.048.575 dòng; `check_plan_current` binding revision/decision trả EXP-7004 | Đáp ứng contract postcondition, T21/T28 và an toàn dữ liệu; backup online dùng SQLite backup API + zip sources |
| 2026-12-31 | P5.2 fix | Verify coi ô/dòng cuối vắng mặt là Missing; backup chỉ cho phép ngoài project hoặc trong backups/; kiểm SHA-256 source trước/sau nén | Tránh từ chối workbook hợp lệ và ngăn backup ghi đè dữ liệu nội bộ hoặc nén source hỏng |
| 2026-12-31 | P6.1 | UI SPA tĩnh dùng hash router + state helper test bằng Node, giữ CSP self; thêm IPC cho quality/recon/review/export/backup/audit; export thao tác trên dataset | Đáp ứng full UI và UI state/E2E tests trong giới hạn store hiện có; các gap persist/React ghi rõ ở STATUS |
| 2026-12-31 | P6.1 fix | Reopen quét sources/ để bảo vệ export; export_start re-check plan trước khi consume ticket; backup name có suffix chống trùng | Tránh ghi đè source sau reopen, giữ ticket khi export lỗi và không mất backup liên tiếp |
| 2026-12-31 | P6.2 | Dùng NSIS + WebView2 offlineInstaller, kiểm tra tĩnh offline trong script/test; parallel run ghi checklist riêng | Không thể build/chạy Windows offline trên máy Linux; X-08 và MVP acceptance vẫn chờ bằng chứng thật |
| 2027-01-01 | CI Windows package | Thêm workflow riêng chạy dispatch/tag v*, dùng runner Windows có mạng để build NSIS WebView2 offline, upload artifact/release | Build .exe không thể làm trên Linux; runtime vẫn không có mạng và test cài đặt thật vẫn là thủ công |
