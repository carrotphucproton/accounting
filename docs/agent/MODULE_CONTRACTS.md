# MODULE_CONTRACTS

Normative boundaries. Signatures may gain private helpers; public shape changes need approval (R-23). `Result<T>` = `Result<T, AppError>`.

## 0. Responsibility boundaries
| Crate | MAY | MUST NOT | May depend on |
|---|---|---|---|
| acc-model | types, ids, hashing | logic with I/O | none |
| acc-ingest | read files, build raw data | decide matches, evaluate formulas | model |
| acc-engine | all deterministic logic | I/O, clock, random | model |
| acc-store | persist, audit chain | business decisions | model |
| acc-export | plan, write, verify | change results | model |
| acc-app | orchestrate, transactions | reimplement engine logic | all above |
| acc-desktop | IPC, dialogs, events | business logic | app, model |
| frontend | display, input | compute amounts or outcomes | generated types |

`acc-export` rereads files through its own use of calamine, so it does not depend on `acc-ingest`.

## 1. Ingest
```rust
pub trait WorkbookReader {                     // impls: OoxmlReader, LegacyReader
    fn capabilities(&self) -> Capabilities;
    fn read(&self, src: &StoredSource, sink: &mut dyn RawSink, cancel: &CancelToken) -> Result<ParseReport>;
}
pub fn guard_and_store(path: &Path, proj: &ProjectDirs, limits: &Limits) -> Result<StoredSource>;
pub fn build_dataset(raw: &RawSheet, spec: &TableSpec) -> Result<(Dataset, RowAccounting)>;
```
| Function | Pre | Post | Side effects | Determinism |
|---|---|---|---|---|
| guard_and_store | regular file within limits | copy exists, hash is of the copy | writes copy | same bytes, same hash |
| read | hash re-verified | all sheets reported as ok or failed | none | same bytes and version, same output |
| build_dataset | spec confirmed by user | RowAccounting sums to used range | none | pure |

## 2. Engine (all pure; same inputs give same outputs)
```rust
pub fn propose_table(sheet: &RawSheet) -> TableProposal;           // never applies itself
pub fn propose_mapping(a: &TableSpec, b: &TableSpec) -> Vec<MappingProposal>;
pub fn normalize(v: &RawValue, spec: &NormSpec) -> (Normalized, Trace);  // idempotent
pub fn profile(view: &DatasetView) -> Vec<ColumnProfile>;
pub fn inspect(view: &DatasetView, rules: &RuleSet, c: &CancelToken) -> Result<QualityReport>;
pub fn validate_config(cfg: &ReconConfig, a: &TableSpec, b: &TableSpec) -> Result<ValidConfig>;
pub fn reconcile(cfg: &ValidConfig, a: &DatasetView, b: &DatasetView, prior: &[Rejection], c: &CancelToken) -> Result<RunResult>;
pub fn cross_check(runs: &[RunResult]) -> Vec<RunDelta>;              // DoubleClaim, I11
pub fn validate_run(cfg: &ValidConfig, a: &DatasetView, b: &DatasetView, r: &RunResult) -> ValidationReport;
pub fn apply_decision(cfg: &ValidConfig, a: &DatasetView, b: &DatasetView, r: &RunResult, d: &Decision) -> Result<RunDelta>;
pub fn suggest(view: &DatasetView, findings: &[Finding]) -> Vec<Suggestion>;
pub fn apply_patch(view: &DatasetView, p: &PatchSet) -> Result<AppliedPatch>;  // includes inverse
```
| Function | Pre | Post | Errors |
|---|---|---|---|
| reconcile | ValidConfig; revisions pinned | I1-I10 hold (I11 via cross_check), or Err | REC, RES, cancelled |
| validate_run | any RunResult | lists every violated invariant; MUST NOT reuse reconcile's indexes | none |
| apply_decision | row hashes match | exclusivity preserved | REC-5004, PAT-4001 |
| apply_patch | all preconditions | all ops or none; inverse restores hash | PAT |

## 3. Store
```rust
pub trait ProjectStore {
    fn write<T>(&self, f: impl FnOnce(&mut Tx) -> Result<T>) -> Result<T>;  // atomic
    fn load_view(&self, d: DatasetId, rev: Revision) -> Result<DatasetView>;
    fn page<Q: PageQuery>(&self, q: Q) -> Result<Page<Q::Item>>;
}
// inside Tx:
fn save_dataset(&mut self, d: &Dataset) -> Result<()>;
fn append_patch(&mut self, p: &AppliedPatch, expected_head: Revision) -> Result<Revision>;
fn save_run(&mut self, r: &ValidatedRun) -> Result<RunId>;   // only type validate_run can produce
fn save_decision(&mut self, run: RunId, expected_seq: u64, delta: &RunDelta) -> Result<u64>;
fn save_run_group(&mut self, runs: &[RunId], deltas: &[RunDelta]) -> Result<RunGroupId>;
// append_patch also marks all dependants of older revisions Stale
fn audit(&mut self, e: AuditEvent) -> Result<AuditSeq>;
```

## 4. Export
```rust
pub fn plan(data: &ExportData, opts: &ExportOptions) -> Result<ExportPlan>;   // pure, lists losses
pub fn write_verified(plan: &ExportPlan, dest: &Destination, c: &CancelToken) -> Result<ExportManifest>;
```
Post: the destination is either a verified file or does not exist. MUST refuse source paths and hashes. Cell values are deterministic; file bytes are not guaranteed identical.

## 5. Application and tasks
```rust
pub fn submit(job: JobSpec) -> Result<TaskId>;
pub fn cancel(id: TaskId) -> Result<CancelOutcome>;   // TooLate once commit has begun
```

## 6. Tauri IPC
All inputs reject unknown fields. Long commands return `{taskId}`. Errors are `IpcError`.

| Command | Input | Output |
|---|---|---|
| project_create / project_open | name / ticket | ProjectInfo |
| import_pick_files | none | FileTicket[] |
| import_start | tickets | taskId (parse + preview) |
| import_sources | none | SourceInfo[] with sourceId, sheets, parse issues |
| sheet_preview | sheetId, PageReq | Page<RawRow> |
| import_proposals | sourceId | TableProposal[] |
| import_acknowledge | sourceId, issueIds | ok |
| import_confirm | sheetId, TableSpec | taskId (build dataset) |
| dataset_page | datasetId, revision, PageReq | Page<Row> |
| quality_run | datasetId, ruleSetId | taskId |
| findings_page / suggestions_page | runId, PageReq | Page |
| suggestion_accept | id, editedValue? | revision |
| suggestion_reject | id, reason? | ok |
| patch_manual | datasetId, PatchOp[], expectedHead (edit, exclude, restore) | revision |
| patch_undo / patch_redo | datasetId, expectedHead | revision |
| recon_validate_config | ReconConfig | ConfigCheck |
| recon_start | ReconConfig | taskId |
| recon_group_start | referenceDatasetId, ReconConfig[] | taskId |
| recon_reapply_preview / recon_reapply | runId, fromRunId (+ chosen ids) | Decision[] / decisionSeq |
| recon_summary / recon_page | runId, outcome, PageReq | Summary / Page |
| recon_decide | runId, Decision, expectedDecisionSeq | decisionSeq |
| audit_page | filter, PageReq | Page<AuditEvent> |
| export_pick_destination | none | DestinationTicket |
| export_plan / export_start | scope (run, run group or quality run), options / planId, ticket, acknowledgements | ExportPlan / taskId |
| task_status / task_cancel | taskId | TaskState / outcome |

Events: `task://progress` (TaskEvent), `project://changed` ({kind, id}).
```ts
export interface Decision {
  action: "confirm" | "reject" | "unmatch" | "note";
  rowsA: number[]; rowsB: number[];   // Rust: rows_a, rows_b (serde camelCase)
  expectedRowHashes: string[]; reason?: string;
}
```
