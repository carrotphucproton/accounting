# 15. Architecture Decision Records
Status of all: Proposed. Confirm after Phase 0.

## ADR-01. Rust for the core; no Python or C#
- **Context:** Correctness-critical logic, single installer
- **Decision:** All core logic in Rust
- **Alternatives:** Python sidecar; C#/.NET with ClosedXML
- **Advantages:** strong types, one runtime, easy offline packaging
- **Disadvantages:** fewer Excel libraries, slower UI-side iteration
- **Risks:** legacy files may parse poorly
- **Reversal conditions:** a required format fails in calamine and a narrow isolated adapter passes the same fixtures

## ADR-02. Tauri 2
- **Context:** Offline desktop with web UI
- **Decision:** Tauri 2 + React
- **Alternatives:** Electron; .NET WPF/WinUI; Qt
- **Advantages:** small, Rust in process, permission model
- **Disadvantages:** depends on system WebView2
- **Risks:** old PCs without WebView2
- **Reversal conditions:** offline WebView2 install fails in the field
- **Phase 0 validation (2026-12-30):** X-08 **BLOCKED** — no Windows 10/11 host or installer in the Phase 0 environment (Linux). Must PASS on clean Windows 10 and 11 with networking disabled before task P6.2; otherwise bundle the fixed WebView2 runtime or reconsider the shell.

## ADR-03. calamine for reading
- **Context:** Need values, formulas, formats
- **Decision:** calamine behind WorkbookReader
- **Alternatives:** umya-spreadsheet; openpyxl; own OOXML parser
- **Advantages:** fast, pure Rust, several formats
- **Disadvantages:** styles only for XLSX; hidden rows/columns not exposed by the API (supplemented by the ADR-14 XML pass)
- **Risks:** silent misread of edge files
- **Reversal conditions:** X-01/X-02 fail; then add a metadata pass or second adapter
- **Phase 0 validation (2026-12-30):**
  - X-01 **PARTIAL**: calamine 0.41 agreed with openpyxl on values, formula text, cached/absent cache, number formats and 1900/1904 dates across `samples/` plus generated edge fixtures. No Excel available and fewer than 30 real-world files; re-check in Phase 1.
  - Date serial 60 (Excel's non-existent 29/02/1900): calamine returns `1900-02-29`, openpyxl returns `1900-02-28`. `acc-ingest` must convert from the raw serial itself (via `as_f64()`) and return Invalid for serial 60; tests cover 59, 60, 61.
  - X-02 **PASS with gap**: sheet visibility and merged regions are available from calamine. Hidden rows/columns are **not** exposed by its API; covered by the OOXML metadata pass in ADR-14.
  - X-03 **PARTIAL**: `.xls` passed (values, Vietnamese text, dates). `.xlsb` is **BLOCKED** until a sample fixture exists; do not claim `.xlsb` support before testing.

## ADR-04. No Polars in MVP
- **Context:** Joins need exact decimals, provenance and custom ambiguity rules
- **Decision:** own typed columns and hash joins
- **Alternatives:** Polars; Arrow
- **Advantages:** one engine, full control, smaller binary
- **Disadvantages:** we write grouping and statistics
- **Risks:** reimplementation bugs
- **Reversal conditions:** profiling or joins miss targets by more than 2x
- **Phase 0 validation (2026-12-30):** X-04 measured on a 4-core/16 GB Linux host. 200k×20: parse 2.65 s + minimal typed build 0.52 s, peak 394 MiB (target <60 s, <1.5 GB) — **PASS**. 1M×20: parse 9.23 s + build 1.27 s, peak 1499.1 MiB, close to the 1.5 GiB ceiling and without SQLite persistence. MVP **temporary support limit is 200k rows**; 1M rows is not supported until persistence and memory targets are re-measured.

## ADR-05. rust_xlsxwriter for export
- **Context:** Only new files are needed
- **Decision:** rust_xlsxwriter
- **Alternatives:** umya-spreadsheet; XlsxWriter in Python
- **Advantages:** maintained, typed, constant-memory option
- **Disadvantages:** cannot modify existing files; numbers are f64
- **Risks:** users expect their formatting back
- **Reversal conditions:** a confirmed requirement to edit templates
- **Phase 0 update (2026-12-30):** R-05 export exception applies (see `agent/AGENT_RULES.md`). Money may be written as a number cell only after converting through f64 and reading it back to exactly the original `Decimal`, and only when it has at most 15 significant digits; otherwise write it as text. No arithmetic or totals use f64.

## ADR-06. No DuckDB
- **Context:** Analytics load is modest
- **Decision:** none
- **Alternatives:** DuckDB for processing or storage
- **Advantages:** no second query engine or type system
- **Disadvantages:** no ad hoc SQL analytics
- **Risks:** none notable
- **Reversal conditions:** multi-million-row analytics become a requirement

## ADR-07. SQLite for persistence
- **Context:** Transactional local state
- **Decision:** SQLite, one DB per project
- **Alternatives:** DuckDB; flat files
- **Advantages:** ACID, constraints, backup API, proven
- **Disadvantages:** row store; chunks are opaque to SQL
- **Risks:** WAL on network drives
- **Reversal conditions:** persistence becomes the measured bottleneck

## ADR-08. Custom columnar memory model
- **Context:** Millions of cells
- **Decision:** typed column vectors + sparse metadata
- **Alternatives:** Vec<Vec<Cell>>; Arrow
- **Advantages:** compact, exact types
- **Disadvantages:** more code
- **Risks:** complexity in formulas/errors
- **Reversal conditions:** Arrow interop becomes necessary

## ADR-09. Synchronous core, async edge
- **Context:** CPU-bound engine
- **Decision:** sync engine on Rayon; async IPC
- **Alternatives:** async everywhere
- **Advantages:** simple, testable, deterministic
- **Disadvantages:** manual cancellation checks
- **Risks:** missed checks delay cancel
- **Reversal conditions:** none expected

## ADR-10. Single process
- **Context:** Simplicity on office PCs
- **Decision:** one process; panic capture per job
- **Alternatives:** parser child process now; multiple workers
- **Advantages:** no IPC layer, easy packaging
- **Disadvantages:** a parser abort kills the app
- **Risks:** hostile files
- **Reversal conditions:** any field abort or fuzz crash that cannot be contained; move ingestion to a child process

## ADR-11. Native Rust matching
- **Context:** Determinism and explainability
- **Decision:** own join logic, strsim for candidates
- **Alternatives:** RapidFuzz in Python
- **Advantages:** one codebase, typed proofs
- **Disadvantages:** fewer algorithms
- **Risks:** candidate quality
- **Reversal conditions:** measured recall of candidates is inadequate

## ADR-12. AI optional and deferred
- **Context:** Core must be deterministic
- **Decision:** no AI code in MVP; later an isolated adapter emitting Suggestions
- **Alternatives:** cloud LLM; embedded model now
- **Advantages:** no privacy or nondeterminism risk
- **Disadvantages:** manual mapping effort
- **Risks:** later retrofit
- **Reversal conditions:** Phase 3 is stable and users show mapping is a main cost

## ADR-13. IPC type generation with ts-rs
- **Status:** Proposed (approved to proceed with Phase 1; confirm before use in product code)
- **Context:** Tauri commands and events need TypeScript types that match the Rust IPC DTOs; `MODULE_CONTRACTS.md` requires generated types and a drift check. No tool was named in the original ADRs.
- **Decision:** Generate TypeScript types from Rust DTOs with `ts-rs` (v11 in the Phase 0 spike); enforce serde `camelCase`; commit generated files and check for drift in CI (per CODING_STANDARDS). Represent 64-bit integers and other values that can exceed JS safe integers as **strings**, never as TS `bigint` or JSON numbers.
- **Alternatives:** `tauri-specta`; hand-written types with a schema contract test; `specta`.
- **Advantages:** derives directly from Rust types, catches field renames at build time, small dependency.
- **Disadvantages:** adds a proc-macro crate; output formatting is basic; Rust type attributes can leak naming decisions.
- **Risks:** `u64` maps to `bigint` by default — must be overridden to `string`; serialization of u64 must match the TS type.
- **Phase 0 validation (2026-12-30):** X-06 **PASS with gap**: `Decision.ts` and `Page.ts` generated with camelCase fields (`rowsA`, `rowsB`, `expectedRowHashes`). Paging 200 rows × 20 columns over 200k rows took avg 0.179 ms / worst 0.325 ms to serialize JSON, far below 200 ms; real Tauri IPC round-trip must be re-measured in P1.7. `u64` defaulted to `bigint`; the spike now exports large totals as `string`.
- **Reversal conditions:** type generation blocks IPC work, serialization drift cannot be caught in CI, or `tauri-specta` becomes clearly simpler.

## ADR-14. OOXML metadata pass and file guard limits
- **Status:** Proposed
- **Context:** X-02 showed calamine detects sheet visibility and merged regions but does not expose hidden rows or columns. X-07 showed a guard is needed before parsing hostile files.
- **Decision:**
  - `acc-ingest` adds a narrow OOXML metadata pass using the existing ZIP decoder and a streaming XML reader (spike used `zip` + `quick-xml`) to read row/column hidden flags from `xl/worksheets/sheetN.xml`. It only supplies metadata; values still come from calamine. Other formats report the gap explicitly.
  - Initial guard limits (subject to field data): regular file ≤ 200 MB, ≤ 10,000 ZIP entries, total uncompressed ≤ 500 MB, per-entry uncompressed ≤ 400 MB, compression ratio ≤ 100:1, encrypted ZIP entries rejected, magic bytes must match the claimed format.
- **Alternatives:** accept the gap and import hidden rows/columns without marking them; parse the whole workbook with our own OOXML reader; another library.
- **Advantages:** preserves calamine for values, detects hidden rows/columns for XLSX/XLSM, rejects bombs/encrypted/truncated files before allocation.
- **Disadvantages:** extra direct dependencies in `acc-ingest`; sheet-name to `sheetN.xml` mapping must resolve workbook rels; hidden rows/columns remain unverified for XLS/XLSB.
- **Risks:** guard ratios can reject legitimate highly repetitive workbooks; hidden metadata reading can silently fail if relationships are mis-resolved.
- **Phase 0 validation (2026-12-30):** hidden row 17 and hidden column 3 detected in `edge_cases.xlsx`, values of the hidden row still read. Hostile corpus rejected with specific ING codes without panic; peak RSS ~3.5 MiB under `ulimit -v`. Guard thresholds and fuzzing (8 hours) remain to be validated in Phase 1.
- **Reversal conditions:** the XML pass causes parser failures on field files, guard limits block legitimate files, or calamine adds native hidden row/column APIs.
