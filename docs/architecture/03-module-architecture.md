# 03. Module Architecture

Layers may depend only downward, following the crate graph in file 02. M16 to M18 and M19 are Rust modules inside `recon`, not separate crates.

| Layer | Modules |
|---|---|
| Presentation | M01 Desktop Shell, M02 Frontend UI |
| Application | M03 Application Layer, M04 Task Orchestrator, M26 Logging and Diagnostics |
| Ingestion | M05 Workbook Adapter, M06 Excel Reader |
| Domain model | M08 Unified Data Model |
| Deterministic engine | M09 Data Profiling, M10 Schema Detection, M11 Column Mapping, M12 Normalization, M13 Data Quality, M14 Rule Engine, M15 Reconciliation, M16 Exact Matching, M17 Composite Matching, M18 Fuzzy Candidates, M19 Conflict Resolution, M20 Validation, M21 Suggestion, M22 Patch Management |
| Infrastructure | M07 Excel Writer, M23 Audit, M24 Export, M25 Project Storage |
| Deferred | M27 AI Adapter |

## Presentation

### M01 Desktop Shell

| Field | Value |
|---|---|
| Location | src-tauri (Rust) |
| Purpose | Host the WebView and expose IPC |
| Responsibilities | commands, native dialogs, file tickets, events, capability config |
| Input | IPC requests |
| Output | IPC responses, events |
| Internal deps | acc-app |
| External deps | tauri, serde |
| Public interface | commands in MODULE_CONTRACTS section 6 |
| Errors | maps AppError to IpcError; no business errors of its own |
| Data owned | file tickets (memory) |
| Sync/async | async |
| Bound | I/O |
| Required tests | ticket cannot be forged or reused across sessions; unknown fields rejected |

### M02 Frontend UI

| Field | Value |
|---|---|
| Location | frontend (TypeScript) |
| Purpose | Present data and collect decisions |
| Responsibilities | views, forms, virtualized tables, review queue |
| Input | DTO pages, events |
| Output | commands |
| Internal deps | generated ipc types |
| External deps | React, TanStack, Zustand |
| Public interface | ipc client |
| Errors | error boundary per route; shows code and action |
| Data owned | view state only |
| Sync/async | async |
| Bound | I/O |
| Required tests | loading/error/empty states; no amount arithmetic (lint) |

## Application

### M03 Application Layer

| Field | Value |
|---|---|
| Location | acc-app (Rust) |
| Purpose | Use cases and transaction boundaries |
| Responsibilities | orchestrate engine, ingest, store, export; emit audit |
| Input | validated requests |
| Output | DTOs |
| Internal deps | engine, ingest, store, export |
| External deps | none |
| Public interface | one struct per use case |
| Errors | wraps lower errors with context, never swallows |
| Data owned | nothing persistent |
| Sync/async | sync inside jobs |
| Bound | mixed |
| Required tests | use case with in-memory store: rollback on failure |

### M04 Task Orchestrator

| Field | Value |
|---|---|
| Location | acc-app (Rust) |
| Purpose | Run long jobs safely |
| Responsibilities | queue, one heavy job, progress, cancel, panic capture |
| Input | JobSpec |
| Output | TaskId, TaskState events |
| Internal deps | store |
| External deps | rayon, crossbeam-channel |
| Public interface | submit, cancel, status |
| Errors | job panic becomes INT-9001 and task Failed |
| Data owned | task table |
| Sync/async | async boundary |
| Bound | mixed |
| Required tests | cancel leaves no partial commit; queue full returns RES-6002 |

### M26 Logging and Diagnostics

| Field | Value |
|---|---|
| Location | acc-app (Rust) |
| Purpose | Redacted logs and reports |
| Responsibilities | structured events, rotation, diagnostic bundle |
| Input | events |
| Output | log files |
| Internal deps | none |
| External deps | tracing |
| Public interface | log macros with safe fields |
| Errors | logging failure never fails a job |
| Data owned | log folder |
| Sync/async | async appender |
| Bound | I/O |
| Required tests | cell values never appear in logs |

## Ingestion

### M05 Workbook Adapter

| Field | Value |
|---|---|
| Location | acc-ingest (Rust) |
| Purpose | Hide reader differences; declare capabilities |
| Responsibilities | format detection, guard limits, capability report |
| Input | file path (internal) |
| Output | RawWorkbook, ParseReport |
| Internal deps | acc-model |
| External deps | sha2, zip |
| Public interface | WorkbookReader trait |
| Errors | ING-* codes |
| Data owned | source copy |
| Sync/async | sync |
| Bound | I/O |
| Required tests | wrong extension, zip bomb, encrypted, truncated |

### M06 Excel Reader

| Field | Value |
|---|---|
| Location | acc-ingest (Rust) |
| Purpose | Stream cells, formulas, styles |
| Responsibilities | per-sheet streaming, date system, merged regions |
| Input | source copy |
| Output | RawCell stream |
| Internal deps | M05 |
| External deps | calamine |
| Public interface | XlsxReader, LegacyReader |
| Errors | cell-level problems recorded, file-level fail |
| Data owned | none |
| Sync/async | sync |
| Bound | both |
| Required tests | fixtures per type; differential test against openpyxl |

## Domain model

### M08 Unified Data Model

| Field | Value |
|---|---|
| Location | acc-model (Rust) |
| Purpose | Shared types |
| Responsibilities | ids, values, refs, errors |
| Input | n/a |
| Output | n/a |
| Internal deps | none |
| External deps | rust_decimal, chrono, serde |
| Public interface | public types |
| Errors | typed constructors reject invalid states |
| Data owned | definitions only |
| Sync/async | sync |
| Bound | CPU |
| Required tests | serialization round trip; hash stability |

## Deterministic engine

### M09 Data Profiling

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Describe columns |
| Responsibilities | counts, types, patterns, min/max, distinct |
| Input | Dataset |
| Output | ColumnProfile |
| Internal deps | M08 |
| External deps | rayon |
| Public interface | profile(&Dataset) |
| Errors | cannot fail on data; returns counts of invalid |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | parallel equals sequential |

### M10 Schema Detection

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Propose header row and types |
| Responsibilities | scoring with evidence; total and blank row classification |
| Input | RawSheet sample + full scan |
| Output | TableProposal |
| Internal deps | M08, M09 |
| External deps | none |
| Public interface | propose(&RawSheet) |
| Errors | low evidence returns NeedsUser |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | multi-row headers, title rows, total rows |

### M11 Column Mapping

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Map columns across tables |
| Responsibilities | name similarity, type compatibility; user confirms |
| Input | two TableSpecs |
| Output | MappingProposal |
| Internal deps | M08, M09 |
| External deps | strsim |
| Public interface | propose_mapping |
| Errors | never auto-applies |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | renamed and accented headers; type mismatch refused |

### M12 Normalization

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Raw to typed canonical values |
| Responsibilities | versioned profiles per column |
| Input | RawValue, NormSpec |
| Output | NormalizedValue + trace |
| Internal deps | M08 |
| External deps | unicode-normalization |
| Public interface | normalize(value, spec) |
| Errors | returns Invalid{reason}, never guesses |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | idempotence property; locale cases |

### M13 Data Quality

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Run a quality inspection |
| Responsibilities | select rules, aggregate findings, per-rule status |
| Input | Dataset, RuleSet |
| Output | QualityReport |
| Internal deps | M14, M09 |
| External deps | none |
| Public interface | inspect() |
| Errors | failed rule marked Errored, report marked Incomplete |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | incomplete run never shows as clean |

### M14 Rule Engine

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Execute versioned rules |
| Responsibilities | ordering, dependencies, config validation |
| Input | Rule, context |
| Output | Finding list |
| Internal deps | M08 |
| External deps | none |
| Public interface | trait Rule |
| Errors | VAL-3xxx (rule errors) |
| Data owned | rule registry |
| Sync/async | sync |
| Bound | CPU |
| Required tests | determinism, cycle detection |

### M15 Reconciliation

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Orchestrate passes and outcomes |
| Responsibilities | partition, locking, classification |
| Input | two views, ReconConfig |
| Output | RunResult |
| Internal deps | M16-M19 |
| External deps | rayon |
| Public interface | reconcile() |
| Errors | REC-* |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | conservation and permutation properties |

### M16 Exact Matching

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Unique exact-key pairing |
| Responsibilities | hash join on canonical typed key |
| Input | open records |
| Output | pairs, ambiguous groups |
| Internal deps | M12 |
| External deps | none |
| Public interface | run_pass(Exact) |
| Errors | n/a |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | duplicate keys never paired |

### M17 Composite Matching

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Multi-column and group matching |
| Responsibilities | same join with tuple keys; 1:N sum check |
| Input | open records |
| Output | pairs, groups |
| Internal deps | M12 |
| External deps | none |
| Public interface | run_pass(Composite/Group) |
| Errors | overflow is REC-5003 |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | separator collisions impossible; partial group not matched |

### M18 Fuzzy Candidates

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Suggest possible pairs |
| Responsibilities | blocking, scoring, top-k |
| Input | open records |
| Output | Candidate list |
| Internal deps | M12 |
| External deps | strsim |
| Public interface | candidates() |
| Errors | block too large is reported, not truncated silently |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | score 1.0 still only Potential |

### M19 Conflict Resolution

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Classify differences and apply decisions |
| Responsibilities | field diffs, contradiction check, exclusivity on manual decisions |
| Input | groups, Decision |
| Output | updated states |
| Internal deps | M08 |
| External deps | none |
| Public interface | apply_decision() |
| Errors | REC-5004 exclusivity, PAT-4001 stale |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | second claim of a record rejected |

### M20 Validation

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Independent invariant checking |
| Responsibilities | conservation, exclusivity, sums, rule satisfaction |
| Input | inputs, RunResult |
| Output | ValidationReport |
| Internal deps | M08 |
| External deps | none |
| Public interface | validate_run() |
| Errors | violation is fatal INT-9002 |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | mutation tests: corrupted result is caught |

### M21 Suggestion

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Turn findings into proposals |
| Responsibilities | evidence, proposed PatchSet |
| Input | findings |
| Output | Suggestion list |
| Internal deps | M12, M22 |
| External deps | none |
| Public interface | suggest() |
| Errors | no proposal if uncertain |
| Data owned | none |
| Sync/async | sync |
| Bound | CPU |
| Required tests | no suggestion mutates data |

### M22 Patch Management

| Field | Value |
|---|---|
| Location | acc-engine (Rust) |
| Purpose | Reversible overlay |
| Responsibilities | preconditions, apply, inverse, undo/redo |
| Input | PatchSet, revision |
| Output | new revision |
| Internal deps | M08 |
| External deps | none |
| Public interface | apply, undo, redo |
| Errors | PAT-* |
| Data owned | revision logic |
| Sync/async | sync |
| Bound | CPU |
| Required tests | apply then undo restores hash |

## Infrastructure

### M07 Excel Writer

| Field | Value |
|---|---|
| Location | acc-export (Rust) |
| Purpose | Typed xlsx writing |
| Responsibilities | cells, formats, sheet splitting, safe strings |
| Input | ExportPlan |
| Output | temporary .xlsx |
| Internal deps | acc-model |
| External deps | rust_xlsxwriter |
| Public interface | XlsxSink |
| Errors | EXP-* |
| Data owned | temporary file |
| Sync/async | sync |
| Bound | both |
| Required tests | strings starting with = stay strings; long digits stay text |

### M23 Audit

| Field | Value |
|---|---|
| Location | acc-store (Rust) |
| Purpose | Append-only hash-chained log |
| Responsibilities | append within caller's transaction, verify |
| Input | AuditEvent |
| Output | sequence, hash |
| Internal deps | M25 |
| External deps | sha2 |
| Public interface | append, verify_chain |
| Errors | broken chain makes project read-only |
| Data owned | audit_event |
| Sync/async | sync |
| Bound | I/O |
| Required tests | tamper detected |

### M24 Export

| Field | Value |
|---|---|
| Location | acc-export (Rust) |
| Purpose | Plan, write, verify, publish |
| Responsibilities | sheet plan, losses, re-read verification, atomic rename |
| Input | run id, options |
| Output | file + manifest |
| Internal deps | M07, M08 (acc-app runs M20 first) |
| External deps | calamine (reread only) |
| Public interface | export() |
| Errors | EXP-* |
| Data owned | export folder |
| Sync/async | sync |
| Bound | both |
| Required tests | interrupted export leaves no file |

### M25 Project Storage

| Field | Value |
|---|---|
| Location | acc-store (Rust) |
| Purpose | Persist and reopen |
| Responsibilities | schema, migrations, chunks, paged queries |
| Input | domain objects |
| Output | domain objects |
| Internal deps | acc-model |
| External deps | rusqlite, postcard, zstd |
| Public interface | repository traits |
| Errors | STO-* |
| Data owned | project.db |
| Sync/async | sync, one writer |
| Bound | I/O |
| Required tests | migration from each prior version; kill during write |

## Deferred

### M27 AI Adapter

| Field | Value |
|---|---|
| Location | not built in MVP |
| Purpose | Future optional suggestions |
| Responsibilities | mapping hints, explanations |
| Input | redacted context |
| Output | Suggestion (origin AiSuggestion) |
| Internal deps | M21 |
| External deps | local model, TBD |
| Public interface | none yet; do not create the trait until Phase 7 |
| Errors | unavailable is normal |
| Data owned | none |
| Sync/async | async |
| Bound | CPU |
| Required tests | app passes all tests without it |
