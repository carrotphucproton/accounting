# STATUS

Cập nhật: 2026-12-31.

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
| P1.5 fix | Sửa 9 điểm kiểm tra độc lập: guard trên temp copy, preflight ZIP, hash streaming, xmlmeta theo rel, verify hash khi đọc, cảnh báo capability, giới hạn sheet/hidden, fixture + test | `ed6ba1a` |
| P1.5b | Write API ép audit event ở mức kiểu bằng `AuditEntry`, compile-fail doctest, rà mọi đường ghi | xem commit P1.5b |
| P1.6 fix | Giữ thứ tự cột theo TableSpec khi lưu/đọc, ghi invalid reason vào metadata, siết nhận diện dòng tổng | xem commit P1.6 fix |
| P1.7 fix | Input IPC strict, CSP strict, import rollback/ticket giữ, preview cache theo (row,col), validate DatasetId, UI hiện lỗi/cảnh báo sheet | xem commit P1.7 fix |
| P2.1 fix | NFC ghép bù mọi thứ tự dấu, code ưu tiên trước date/separator, Number→Code, pattern d/M/yy, precision sau làm tròn | xem commit P2.1 fix |
| P2.2 | Profiling cột, Rule trait/RuleSet/inspect, 15 built-in rules, fixture test | xem commit P2.2 + P2.2 fix |
| P2.3 | Declarative user rules (JSON closed operators), suggestions, fuzz target rule JSON | xem commit P2.3 |
| P3.1 | Naive reference reconciler test-only (O(n*m)) + hand cases T08/T09/T10 | xem commit P3.1 |
| P3.2 | Mapping proposals and ReconConfig validation (T16) | xem commit P3.2 |
| P3.3 | `validate_run` độc lập với engine + `RunResult`/`ValidationReport` + test mutated results | xem commit P3.3 |
| P3.4 | `reconcile` exact/composite/normalized passes, guard key, contradiction, differential vs oracle | xem commit P3.4 |
| P3.5 | Group stage 1:N sum check + contradiction identity pass | xem commit P3.5 |
| P3.5b | `cross_check` DoubleClaim, `apply_cross_check`, `validate_run_group` I11 (T27) | xem commit P3.5b |
| P3.6 | Fuzzy candidates (blocking, score, top-K, Potential, never confirms) | xem commit P3.6 |
| P3.7 | Golden gate synthetic zero false auto + perf reconcile 20k debug | xem commit P3.7 |
| P4.1 | Patch engine apply/inverse, SetCell/Exclude/Restore, hash preconditions, T19 | xem commit P4.1 |
| P4.2 | Decision transitions, exclusivity, review API, T26 rejection persistence | xem commit P4.2 |
| P5.1 | Export plan, xlsx writer an toàn (T22), giới hạn ô/15 chữ số | xem commit P5.1 |
| P5.1 fix | Tên sheet theo quy tắc Excel (UTF-16, ký tự cấm, unique không phân biệt hoa thường), Invalid ghi marker + loss, giới hạn ô đếm UTF-16 | xem commit P5.1 fix |
| P5.2 | Reread verification bằng calamine, atomic publish, chặn source path/hash, split sheet, stale plan, backup/restore project | xem commit P5.2 |
| P5.2 fix | Verify chấp nhận ô/dòng cuối Missing; chặn backup vào file nội bộ ngoài backups/; kiểm SHA-256 source trước/sau nén | xem commit P5.2 fix |
| P6.1 | SPA đầy đủ route projects/files/quality/recon/review/history/export; IPC backup/restore/quality/recon/decision/export/audit; test UI state + E2E desktop | xem commit P6.1 |
| P6.1 fix | Nạp source path/hash khi reopen cho export; export_start kiểm tra stale plan + giữ ticket khi lỗi; frontend dùng headRevision; backup_default không ghi đè | xem commit P6.1 fix |
| P6.2 | Cấu hình NSIS + WebView2 offline, script build/kiểm tra offline, checklist parallel run, báo cáo MVP readiness | xem commit P6.2 (Windows build X-08 vẫn BLOCKED) |
| CI Windows package | GitHub Actions `windows-package.yml`: dispatch/tag `v*`, build NSIS offline installer, upload artifact/release | xem commit CI Windows package |

## Kết luận kiểm tra độc lập
- **P1.5 ĐẠT** tại commit `ed6ba1a` theo kiểm tra độc lập ngày 2026-12-30.

## Task kế
- **Windows offline build & parallel run**: chạy `scripts/build_offline_installer.ps1` trên Windows 10/11 sạch và điền `docs/parallel-run.md`; X-08 vẫn BLOCKED trên Linux.

## Giới hạn còn nợ (gom từ các báo cáo)
- Phase 0:
  - X-01 chỉ PARTIAL: chưa đối chiếu bằng Excel thật, chưa đủ 30 file thật.
  - X-03 `.xlsb` BLOCKED (không có mẫu); reader trả ING-2002 unsupported.
  - X-08 BLOCKED: phải PASS trên Windows 10/11 offline trước P6.2.
  - MVP tạm giới hạn 200k dòng; 1M dòng chưa hỗ trợ.
  - `rust_decimal` không biểu diễn giá trị ngoài miền ~7.9e28 / scale >28; phải trả lỗi/cờ.
  - OOXML reader dùng `f64` cho số nên không bảo toàn số nguyên >15-16 chữ số (xem ghi chú precision P1.5 fix).
- Model (P1.2):
  - `NormSpec`, `Proof`, `TaskKind`, `InvalidReason`, `Signal`, `Location`... là shape tạm, chốt ở P2/P3 (đã ghi trong architecture/04).
- Store (P1.3/P1.3b/P1.6):
  - Backup hiện chỉ DB migration bằng `VACUUM INTO`, chưa gồm `sources/`, chưa có restore test (P5.2).
  - `load_view`/`dataset_page` mới hỗ trợ revision 0 (base); revision từ patch sẽ làm ở P4.
  - `save_dataset` tạo dòng `worksheet` placeholder nếu chưa có để thỏa FK; source_file/worksheet registry đầy đủ sẽ làm ở P1.7.
  - `dataset_page` hiện load toàn bộ dataset rồi cắt trang; tối ưu paging từng chunk để sau.
  - `AuditEvent` enum đủ 16 loại theo architecture/08; `write_event` ghi event có kiểu, `AuditEntry` vẫn là metadata writer.
  - Đã có write API ép audit ở mức kiểu (P1.5b); audit chỉ là tamper-evident, không chống giả mạo khi kẻ tấn công ghi được file.
  - Đường ghi miễn audit (P1.5b): `upsert_task` và `interrupt_running_tasks` chỉ sửa bảng `task` (trạng thái vận hành/lỗi/metrics, không phải dữ liệu kế toán); migration schema trong `migrate.rs` chạy trước khi có `audit_event` và có backup trước migration; tạo file lock là phối hợp filesystem, không phải dữ liệu project. Mọi ghi `setting`, `column_chunk` và dữ liệu nghiệp vụ khác đi qua `ProjectStore::write` bắt buộc có `AuditEntry`.
- Orchestrator/logging (P1.4):
  - Progress chỉ log, chưa lưu metrics vào task row; event `task://progress` đã có ở lớp desktop thin slice? chưa phát event WebView.
  - Cancel task trong queue không bị xóa khỏi queue; chỉ bị đánh dấu khi tới lượt.
  - Chưa rotation retention 14 ngày, chưa có diagnostic report.
  - Task error chỉ lưu mã lỗi, chưa message_key/params.
- Ingest/Dataset (P1.6):
  - `RawSheet`/`RawCell`/`SheetMeta`/`SheetVisibility` đã chuyển sang `acc-model` để `acc-engine` không phụ thuộc `acc-ingest`.
  - `build_dataset` chuyển kiểu cơ bản (T02 format `000000`, T05 serial 59/60/61/1904, T17 row accounting); normalization đầy đủ vẫn ở P2.1.
  - `CellMetadata.invalid` ghi lý do `Series60`/`OutOfRange`/`FormulaError`/`MissingValue`/`NotParseable` cho ô không chuyển kiểu được; `load_view` lưu/đọc lại đúng metadata này.
  - Thứ tự cột khi `load_view` lấy theo `column_order` đã lưu trong `dataset.spec`, không sắp theo `source_col`.
  - Dòng tổng chỉ khớp chính xác `Tổng`, `Tổng cộng`, `Total`, `Tong`, `Tong cong` (sau trim/bỏ dấu `:`), không bắt chuỗi như "Tổng công ty ABC".
  - Chuyển `f64` sang `Decimal` bằng chuỗi ngắn nhất; chưa áp dụng quy tắc 15 chữ số có ý nghĩa (P2.1).
  - `CellMetadata.number_format` lưu `FormatId` băm từ format string, chưa có bảng format gốc.
  - Header proposal dùng heuristic đơn giản (dòng đầu có ≥2 ô text; total row theo từ khóa Tổng/Tong/Total); cần kiểm thêm multi-row header thực tế.
- Desktop/IPC (P1.7):
  - `import_start`/`import_confirm` trong thin slice chạy đồng bộ trong desktop service, trả task id lưu memory; chưa nối vào `TaskOrchestrator`/background worker.
  - UI hiện là HTML/JS tĩnh (`frontend/index.html`, `frontend/app.js`) để test luồng import/preview; UI React đầy đủ ở P6.1.
  - File dialog dùng `tauri-plugin-dialog`; ticket chỉ lưu trong memory, dùng một lần, không giữ qua restart (đúng yêu cầu ticket mỏng).
  - Chưa chạy WebView thật; E2E hiện test qua lớp `Desktop` (ticket, preview, confirm, dataset page, reopen), Tauri compile check đã qua.
  - `import_pick_files`/preview đã phân trang từ cache `(row,col)` theo offset/limit; IPC `PageDto` trả `total` dạng string theo ADR-13.
  - `import_confirm` chỉ ghi `ImportCommitted` (không ghi `SchemaConfirmed`); `DatasetId` từ client được kiểm tra chưa tồn tại (`USR-1001` nếu trùng).
  - Frontend hiển thị `errorCode` của sheet lỗi và warnings `ING-W001`/`ING-W002`, disable preview sheet lỗi.
  - CSP strict và capability Tauri chỉ `core:default` + `dialog:allow-open`.
  - Source registry chưa lưu DB đầy đủ; reopen chỉ kiểm dataset đã commit.
- Normalization (P2.1):
  - `normalize()` xử lý Empty/Text/Number/DateSerial/IsoDateTime/Bool/Error/Unknown; trả `Normalized` + `Trace` với step id ổn định.
  - Số `f64` được làm tròn 15 chữ số có nghĩa (half-even qua `from_scientific`); giá trị tuyệt đối ≥ 1e15 trả `Invalid(PrecisionLost)` (Q-PRECISION handoff).
  - Text có pattern ngày mới parse; không có pattern mà giống ngày trả `Invalid(AmbiguousDate)`; số có dấu phân cách khi chưa khai báo trả `Invalid(AmbiguousSeparator)`.
  - NFC tự sinh bảng cho Latin/Vietnamese (không thêm crate `unicode-normalization`); ghép bù thử mọi hoán vị dấu (tối đa 4 dấu) nên `e + 0302 + 0323` = `ệ`, `a + 0301 + 0306` = `ắ`, `a + 0302 + 0309 + n` = `ẩn`; Unicode ngoài bảng Latin/Vietnamese chưa compose.
  - Profile `code`/`strip_leading_zeros` đi nhánh Code trước mọi suy đoán ngày/số; `RawValue::Number` trong cột Code trả `Normalized::Code`.
  - `date_pattern` hỗ trợ `d`, `M`, `yy`; sau làm tròn 15 chữ số vẫn kiểm |value| ≥ 1e15 → `PrecisionLost`.
  - Chưa xử lý formula cached-value flag (normalize chỉ nhận RawValue; P2.2 rule Q-FORMULA-NOCACHE sẽ dùng metadata).
  - `NormSpec.profile` hiện dùng chuỗi quy ước (`strict`, `code`, `integer`, `date1904`); chưa có registry profile versioned.
- Quality (P2.2):
  - Đã có `profile(view) -> Vec<ColumnProfile>` (chỉ dòng Data), `Rule` trait, `RuleSet`, `inspect()` với RuleStatus Ran/Skipped/Errored và fingerprint finding.
  - 15 built-in rule id theo architecture/07; `Q-SCHEMA-DIFF` trả `Skipped` vì chưa có bảng so sánh; `Q-TAXID-SHAPE` chỉ chạy khi cấu hình cột; `Q-ZERO-LOST-RISK` thấy sparse metadata (build_dataset ghi Number + number_format cho cột Code); `Q-DUP-KEY` ghép tuple nhiều cột và phát 1 finding/nhóm; `Q-CODE-ZERO` chỉ bắn khi có >=2 chuỗi khác nhau; `Q-OUTLIER-MAD` dùng ngưỡng xấp xỉ 3*MAD (chưa phải robust z-score đầy đủ); `Q-NAME-VARIANT` finding chưa có cell refs chi tiết.
  - `RuleConfig` hiện có rule/severity/columns/params; rule JSON declarative đầy đủ để P2.3.
  - `inspect` kiểm tra trùng id/thiếu phụ thuộc/chu trình `depends_on` (VAL-3003/VAL-3004), sắp topo trước priority/id; cancel được kiểm tra định kỳ mỗi 4096 dòng trong các vòng lặp row và trả `RES-6001`.
- Decisions/review (P4.2):
  - `apply_decision` / `apply_decision_to_run`: kiểm expected row hashes (`PAT-4001`), exclusivity (`REC-5004`), Confirm PendingReview -> Matched, Confirm Conflict -> Conflict (UserConfirmed), Reject/Unmatch -> Unmatched (UserRejected), Note giữ nguyên, Confirm Potential/Ambiguous tạo Manual group kèm diffs; validate_run lại sau decision.
  - `decision_rejection` tạo `Rejection` hash key+compare để lần reconcile sau không auto-confirm cặp đã reject; T26 test patch note không liên quan rồi rerun vẫn PendingReview.
  - Test đủ transition, stale hash, exclusivity, reject rejection.
  - P4.2 fix: Reject/Unmatch cho phép trên cặp AutoConfirmed/Matched (chỉ chặn REC-5004 nếu row matched nằm ngoài target group); `decision_rejection`/reconcile kiểm rejection hash theo mọi pass; manual group dùng Origin::User; test reject auto-confirmed và pair chỉ match pass 2.
  - Giới hạn: decision chưa lưu store/audit, chưa có decision sequence/optimistic concurrency ngoài row hash, chưa có API note lưu vết; confirm Ambiguous nhiều dòng tạo manual group một lần; `Rejection` chưa có source reference, kế hoạch bổ sung ở P5.
- Patch engine (P4.1):
  - `acc-model::patch`: `PatchSetId`, `PatchKind`, `PatchOp` (SetCell/ExcludeRow/RestoreRow), `PatchSet`, `AppliedPatch`; thêm `RowClass::Excluded`.
  - `apply_patch` all-or-nothing trên clone view, kiểm dataset id, cell/row hash precondition (`PAT-4001`), normalize new value theo cột, trả inverse ops và revision+1, hash before/after; `cell_hash`/`row_hash`/`dataset_hash` deterministic trên normalized value + row class.
  - Test T19 apply/undo/redo hash trở lại chính xác, stale hash bị từ chối, all-ops-none, Exclude/Restore round-trip.
  - Inverse SetCell dùng `PatchOp::SetCellExact` lưu `Normalized` nguyên vẹn (Decimal/i64/Date/Text), không ép qua f64/i32; test Decimal `12345678901234567890.123456789` và integer `5_000_000_000` undo khớp hash.
  - ExcludeRow chỉ cho `RowClass::Data`; TotalRow/Blank bị từ chối và không đổi hash; patch rỗng bị từ chối.
  - Hỗ trợ Decimal cột có currency và Money column với `RawValue::Number`/`Text`; hash inverse lấy từ giá trị thực sau khi set.
  - `set_value` xử lý `Normalized::Missing` và `Invalid(MissingValue)` cho mọi ColumnValues bằng cách xoá slot (None); test apply/undo ô rỗng cho Text/Code/Decimal/Date/DateTime/Bool.
  - Giới hạn: chưa check rule version, chưa lưu PatchSet/audit/redo stack vào store; row exclusion dùng RowClass::Excluded nên reconcile coi là excluded.
- Packaging/MVP (P6.2):
  - `src-tauri/tauri.conf.json` bật bundle NSIS và `webviewInstallMode: offlineInstaller`; CSP không cho remote; capability chỉ core/dialog.
  - Thêm `scripts/check_offline_ready.py` và `scripts/build_offline_installer.ps1` (build --offline --locked, test frontend, ký/xuất SHA-256), test `offline_package` kiểm config không có network API/plugin.
  - Thêm `docs/parallel-run.md` và `docs/mvp-readiness.md` ghi trung thực: X-08 Windows 10/11 offline, đo 200k release, mở Excel thật và parallel run 3 kỳ chưa thực hiện được trong môi trường Linux hiện tại.
  - Giới hạn: chưa tạo được installer .exe trên máy Linux này; chưa có chữ ký số; không tuyên bố đạt MVP acceptance khi chưa có bằng chứng thật.
  - CI mới `.github/workflows/windows-package.yml` chạy `windows-latest` khi `workflow_dispatch` hoặc push tag `v*`: cài Rust 1.101.0/Node/Tauri CLI v2, chạy offline config check, frontend test, fmt, clippy, test, build NSIS, upload artifact `windows-offline-installer` và tạo GitHub Release cho tag. Runner Windows được phép dùng mạng khi build để tải WebView2 offline installer; yêu cầu offline chỉ áp dụng khi cài/chạy. Việc test cài đặt trên Windows 10/11 sạch, đo 200k release, mở Excel thật và parallel run vẫn phải làm thủ công theo `docs/parallel-run.md`.
- Desktop/UI (P6.1):
  - Frontend tĩnh (`frontend/index.html`, `app.js`, `state.js`, `style.css`) có hash router cho `/projects`, `/p/:id/files`, `/p/:id/quality`, `/p/:id/recon/new`, `/p/:id/recon/:run`, `/p/:id/review`, `/p/:id/history`, `/p/:id/export`; AppShell, TaskTray, ErrorDialog, trạng thái loading/empty/error/incomplete.
  - Files: pick/inspect/import, sheet preview có phân trang, chọn kiểu cột, xác nhận dataset, xem dataset page. Quality: chạy `inspect`, hiển thị finding/rule/suggestion. Recon: form pass/key/compare, validate/start, summary, tab outcome, phân trang dòng. Review: chọn dòng A/B, so sánh text hai phía, confirm/reject/unmatch/note; outcome rủi ro không bulk-confirm và không auto-focus confirm. History: audit timeline. Export: plan, danh sách losses bắt buộc acknowledge, chọn đích, write verified.
  - IPC/Desktop thêm `project_list`, `dataset_list`, `quality_run`, `recon_validate/start/summary/page/decide`, `audit_page`, `backup_create/pick`, `project_restore`, `export_plan/pick_destination/start`; input strict deny unknown fields; capability thêm `dialog:allow-save`.
  - Test UI state bằng `node --test frontend/state.test.cjs`; E2E desktop thêm luồng quality/export/backup/audit.
  - P6.1 fix: `export_data` quét `sources/` sau reopen để đưa đủ protected path/hash; `export_start` kiểm tra plan hiện hành (`EXP-7004`), chỉ consume destination ticket sau khi ghi thành công; frontend dùng `headRevision`; `backup_default` thêm hậu tố chống trùng.
  - Giới hạn: UI dùng JS tĩnh thay vì React/TanStack/Zustand như tài liệu; chưa có undo/redo patch, accept suggestion, patch manual, reapply preview, group review; recon/quality/decision chưa persist store/audit (các gap P3/P4); export scope hiện là dataset; chưa chạy WebView thật.
- Export (P5.2):
  - `write_verified()` ghi file tạm cùng thư mục, reopen verify bằng calamine (sheet list, thứ tự cột, row count, type/value từng ô), tính manifest digest và SHA-256 file, rồi atomic rename; lỗi/cancel xóa file tạm.
  - Chặn destination trùng source path hoặc khớp source hash (`protected_paths`/`protected_hashes`) trước khi ghi.
  - Sheet >1.048.575 dòng được split thành `Tên (2)`, `Tên (3)`...; plan lưu binding revision/decision và `check_plan_current()` trả EXP-7004 khi dữ liệu đổi (T28).
  - Backup project: SQLite online backup API + `sources/` vào zip, `backup_to()` ghi audit `BackupCreated`; restore verify hash từng source, `integrity_check`, audit/chunk verification rồi atomic rename thư mục.
  - P5.2 fix: verify chấp nhận dòng/ô cuối vắng mặt như Missing; backup từ chối destination là project.db, nằm trong sources/ hoặc file nội bộ ngoài backups/; kiểm Sha256 source trước khi nén và đọc lại archive sau khi nén, mismatch trả TamperDetected và không tạo archive.
- Export (P5.1):
  - `acc-export` định nghĩa `ExportData`/`ExportSheet`/`ExportColumn`/`ExportOptions`/`ExportPlan`/`Destination`/`ExportManifest`; `plan()` kiểm sheet rỗng/trùng tên, số cột dòng, độ dài text tối đa 32.767 ký tự (EXP-7003 báo tọa độ, không chứa giá trị).
  - `write_verified()` ghi xlsx bằng `rust_xlsxwriter`, mọi Text/Code dùng `write_string` nên chuỗi bắt đầu `=` vẫn là chuỗi (T22); Number/Decimal/Money ≤15 chữ số có nghĩa ghi number cell, >15 chữ số ghi text và ghi vào `plan.losses` để người dùng xác nhận; Date/DateTime ghi text ISO; Missing ghi ô trống.
  - P5.2 đã bổ sung split sheet, reread verification, atomic rename, chặn source path/hash, stale-plan check và backup/restore; chưa có manual open trong Excel thật và chưa nối export/backup vào IPC/UI (P6.1).
  - P5.1 fix: tên sheet kiểm 1..=31 UTF-16, cấm `[ ] : * ? / \`, không đầu/cuối `'`, unique theo lowercase; `Invalid` ghi `[invalid]` và có loss entry tọa độ; giới hạn 32.767 đếm UTF-16 code unit.
- Reconciliation golden/perf (P3.7):
  - `tests/golden_gate.rs` kiểm zero false auto-confirmed với đúng dataset input từng case: kiểm group 1:1/1:N, pass/group autoConfirm, diffs rỗng, pass key + guard key duy nhất 1:1, compare field present/equal tolerance, outcomes khớp Matched/GroupMatched.
  - Case curated: duplicate key, unique pair, guard collision X-1/X1, composite key trùng một phần, identity pass thứ hai lệch -> PendingReview, group sum lệch -> Conflict, group shared field lệch -> Conflict, fuzzy chỉ Potential.
  - `tests/perf_reconcile.rs` reconcile 20.000 dòng/2 phía (debug) ~1.06s, ngưỡng test 20s.
  - Giới hạn: chưa có golden sets thật từ người dùng (đang chờ ≥30 file đã ẩn danh); ngưỡng perf chính thức 200k/20s (release) chưa đo; test perf chỉ là smoke budget debug.
- Reconciliation fuzzy (P3.6):
  - `RunResult.candidates` và `run_fuzzy_candidates` chạy cho dòng còn Unmatched: block theo `fuzzy.block` hoặc prefix 3 ký tự key pass đầu; similarity Levenshtein trên text key + bonus AmountEqual; top-K theo union mỗi phía; candidate >= minScore -> outcome Potential, không tạo MatchGroup.
  - Block > 25,000,000 cặp bị bỏ qua và ghi diagnostic; không có flag NotSearched riêng.
  - Test candidate Potential không confirm và dưới minScore -> Unmatched.
  - Giới hạn: chưa dùng Jaro-Winkler/Damerau đầy đủ; chưa có date-window blocking/score, chưa lưu candidates vào store, chưa nối review/decision.
- Reconciliation run group (P3.5b):
  - `cross_check(runs)` gom A RowId xuất hiện ở group paired (Matched/GroupMatched/PendingReview) trong ≥2 run, trả `RunDelta` DoubleClaim -> PendingReview cho từng group; `apply_cross_check` hạ group về NeedsReview và outcomes PendingReview.
  - `validate_run_group(runs)` kiểm I11: một A RowId không được auto-confirmed ở ≥2 run; test T27 trước/sau apply.
  - Giới hạn: chưa lưu run group vào store; chưa có flag trường riêng trong RunResult (chỉ delta.flag); cross_check giả định A dùng chung RowId space; chưa nối decision/export.
- Reconciliation group/contradiction (P3.5):
  - Group stage chạy trước pairwise pass: guard group theo `group.keys`; 1 vs >=2; invalid -> Ambiguous; strict key khác nhau -> Ambiguous (T23); sum numeric compare trong tolerance + shared fields -> GroupMatched (auto) hoặc PendingReview; lệch sum/shared -> Conflict; lock toàn bộ group.
  - Contradiction: T10 pair 1:1 khác partner giữa identity pass -> Ambiguous; nếu identity pass khác có key đủ hai phía nhưng khác giá trị thì pair không auto-confirm (PendingReview).
  - Test T11 group sum match/lệch 1, T23 loose key ambiguous, other identity pass mismatch.
  - Giới hạn: sum dùng numeric compare đầu tiên; group chưa có fuzzy/subset search; chưa có CodeUncertain/Precision/flag; group invalid members trong guard group chỉ mark Open ambiguous; group Conflict chưa tạo đủ diffs ngoài aggregate.
- Reconciliation engine (P3.4):
  - `reconcile(cfg,a,b,prior,cancel)` xử lý pass Exact/Composite/Normalized theo thứ tự, khóa row sau khi ghép, guard-key collision, contradiction pre-check giữa identity pass, compare tolerance, auto-confirm theo `ReconPass::auto_confirming`, prior rejection hash, cancel `RES-6001`; gọi `validate_run` trước khi trả.
  - `RunResult` outcomes phủ mọi RowId; non-data rows -> Excluded; required missing/invalid -> Invalid; pair -> Matched/PendingReview/Conflict; unresolved -> Unmatched.
  - Guard key hiện chuẩn hoá NFC/lowercase/bỏ dấu câu/bỏ leading zero trên text; chưa có Vietnamese tone-placement fold đầy đủ. Guard key được tính theo keys của từng pass (không dùng pass đầu cho mọi pass); collision đánh Ambiguous toàn bộ guard group hai phía kể cả dòng Invalid cùng guard key.
  - Test T08, T09, T10, unique pair/conflict, composite tuple, differential 200 case so với oracle cho exact pass.
  - Group pass và fuzzy chưa chạy (P3.5/P3.6); prior rejection mới so hash key+compare, chưa gồm source ref; chưa kiểm flags CodeUncertain/Precision; contradiction hiện bắt cặp 1:1 giữa các identity pass, chưa kiểm identity pass khác có key đủ hai phía nhưng khác giá trị (để P3.5).
- Reconciliation validation (P3.3):
  - `acc-model::review` thêm `RunResult`, `RowOutcome`, `ValidationReport`, `ValidationViolation`, `InvariantId` I1-I10; `validate_run(cfg,a,b,r)` kiểm độc lập không dùng index của engine.
  - Đã kiểm: I1 outcome đủ/duy nhất theo RowId, I2 tổng outcome = số dòng, I3 sums cột numeric compare theo outcome + báo unparseable, I4 mỗi row tối đa một group, I5 auto-confirm pair/one-to-one, unknown pass, pass không được auto-confirm, compare value; I6 auto group không diffs; I7 group 1:N; I8 Ambiguous/Potential không nằm trong auto group.
  - Giới hạn: I5 chưa kiểm guard uniqueness, xung đột với identity pass khác, CodeUncertain/Precision, prior rejection; I3 chỉ cột numeric trong compare và chỉ tính dòng RowClass::Data; I7 chưa kiểm toàn bộ guard group/sum; I9/I10 (permutation/symmetry) cần reconcile/property test P3.4.
  - P3.3 fix: I4 tách seen_a/seen_b theo `(side, RowId)`; I5 compare kiểm mọi thành viên của group 1:1 và 1:N; decimal_sum/unparseable chỉ tính dòng Data; thêm test valid matched pair, row id trùng giữa A/B, group 3 phần tử lệch amount, header/total không tăng unparseable.
- Reconciliation mapping/config (P3.2):
  - `acc-model::recon` định nghĩa `ReconConfig`, `ReconPass`, `ComparePair`, `GroupConfig`, `FuzzyConfig`, `MappingProposal`; serde `deny_unknown_fields`, camelCase.
  - `propose_mapping(a,b)` so khớp header đã chuẩn hoá NFC/lowercase/bỏ dấu phân cách, fallback Levenshtein; chỉ đề xuất cặp cùng kiểu tương thích (Text/Code, Integer/Decimal, Date/DateTime), không tự áp dụng.
  - `validate_config(cfg,a,b)` trả `ValidConfig` (chỉ tạo qua hàm này), kiểm side dataset, required, pass id/key/profile, compare/tolerance/type compatibility, group keys/tolerance, fuzzy topK/minScore/block; lỗi `VAL-3101` thiếu cột, `VAL-3102` lệch kiểu, `VAL-3103` cấu hình sai, `VAL-3104` sai dataset side.
  - Chưa có mapping UI/confirm flow, chưa dùng `strsim`; similarity tự viết Levenshtein; shape `GroupConfig`/`FuzzyConfig` là tạm, chốt đầy đủ ở P3.5/P3.6.
  - P3.2 fix: `auto_confirming` mặc định chỉ true cho identity Exact/Composite với profile strict; Normalized bắt buộc profile thuộc {strict, trim_case_nfc, code_zero_strip}; tolerance/toleranceDays phải khớp kiểu cột compare (số vs ngày vs text/bool).
- Reconciliation reference (P3.1):
  - `crates/acc-engine/tests/common/reference.rs` là oracle test-only, O(n*m), không được import vào production; hiện hỗ trợ exact/composite keys, loại dòng Excluded/Invalid, compare diffs (Conflict), contradiction giữa các identity pass, autoConfirm và normalization loose.
  - Hand cases: T08 duplicate keys -> Ambiguous; T09 second record equal after normalization -> Ambiguous; T10 two identity passes point to different partners -> Ambiguous; unique pair + compare -> Matched/Conflict; Excluded/Invalid classification.
  - Oracle chưa có group rule, guard key collision, fuzzy candidates và run group; contradiction chỉ dựa trên identity pair 1:1; sẽ dùng cho differential ở P3.4/P3.5.
- Declarative user rules & suggestions (P2.3):
  - `parse_user_rules`/`parse_rule_set` nhận JSON `{ "rules": [...] }`, từ chối unknown fields/operator lạ/id không bắt đầu `U-`/version 0/trùng id/regex lỗi; operators đóng: `required, unique, equals, compare, in_set, length, regex, date_between, sum_equals`.
  - `when` hỗ trợ mọi operator trừ `unique`; `unique` là assert theo cột, nhóm dòng trùng và phát 1 finding/nhóm; `regex` dùng crate `regex = "1"` đã được Hanzo duyệt, pattern giới hạn 512 byte.
  - `suggest(view, findings)` hiện đề xuất trim cho finding `Q-SPACE`/`u.assert` một ô (deterministic, không sửa dữ liệu, `bulk_acceptable=true`); conflict được đánh dấu nếu hai suggestion khác giá trị cho cùng ô; chưa có suggestion cho typo/NFC/date vì chưa đủ bằng chứng tin cậy.
  - Fuzz target `fuzz/fuzz_targets/rule_json.rs` parse JSON rule tùy ý; fuzz chưa chạy dài, mới compile qua workspace test.
  - P2.3 fix: `unique` dùng key chuẩn hoá (Decimal/Money bỏ trailing zeros, Date/DateTime chuẩn); `ordered_rules` coi `depends_on` thiếu là `VAL-3004`; `ConditionDef` từ chối field không dùng theo từng operator; `suggest` dựng map RowId một lần.
- Ingest (P1.5 fix):
  - Hidden rows/cols chỉ có cho OOXML; `.xls` không có và reader trả cảnh báo `ING-W001` (hidden) + `ING-W002` (styles).
  - `.xls` đọc bằng range calamine trong bộ nhớ, không streaming cell; `.xls` mã hoá CFB trả `ING-2003`.
  - Guard chấp nhận OLE `.xls` mã hoá ở bước magic/size (không thể phát hiện nếu chưa parse BIFF); reader trả `ING-2003`. Guard có `max_sheets` mặc định 1000, kiểm tra trên bản copy tạm, preflight EOCD trước `ZipArchive`.
  - Thông báo lỗi ZIP khi central directory có ≥65535 entry đã sửa thành "zip central directory has 65535 or more entries" (mã `ING-2004` giữ nguyên; ZIP64 chưa hỗ trợ).
  - `RawValue::Number` là `f64`: số nguyên 17 chữ số `12345678901234567` bị đọc thành `12345678901234568.0` (fixture `x03_precision.xlsx`). P1.6/P2.1 cần chốt cách xử lý (đọc text gốc từ XML hoặc cảnh báo mất chính xác) trước khi normalize tiền/giá trị lớn.
  - Formula thiếu cache mới dừng ở `CachedState::Absent`; chuyển thành `Invalid(NoCachedValue)` ở bước normalize/P1.6.
  - Test `large_200k` giữ toàn bộ RawCell trong bộ nhớ test và mất ~2 phút.
  - Chưa test IPC Tauri thật (P1.7); fuzz mới chạy 10 phút, chưa nightly 8 giờ.

## Việc đang chờ Hanzo
- Xác nhận chính thức ADR-13 (ts-rs) và ADR-14 (OOXML metadata pass + guard limits) đang ở trạng thái Proposed.
- Cung cấp mẫu `.xlsb` (nếu muốn hỗ trợ) và môi trường Windows 10/11 cho X-08.
- Cung cấp ≥30 file thật đã ẩn danh cho kiểm chứng X-01/reader và golden sets.
