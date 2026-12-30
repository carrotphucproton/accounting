# 14. Module Contracts and Errors

The normative signatures are in [`../agent/MODULE_CONTRACTS.md`](../agent/MODULE_CONTRACTS.md). This file explains the boundaries and the error system.

## How boundaries prevent coupling
- Crate dependencies are one-way and checked in CI (file 02 graph).
- `acc-engine` sees only `acc-model` types: no calamine, SQLite, Tauri or clock.
- Third-party types never appear in another crate's public API.
- IPC DTOs live in `acc-desktop`; domain types are converted, not exposed.

## Error structure
```rust
pub struct AppError {
    pub code: ErrorCode, pub category: Category, pub severity: Severity,
    pub message_key: &'static str, pub params: BTreeMap<&'static str, SafeValue>,
    pub context: Vec<Location>, pub retryable: bool, pub action: Option<UserAction>,
    pub correlation_id: Uuid,
}
```
| Prefix | Category | Examples |
|---|---|---|
| USR-1xxx | user | invalid config, missing mapping |
| ING-2xxx | file and parsing | unreadable, unsupported, encrypted, limit, truncated |
| VAL-3xxx | data validation blocking an operation | type mismatch |
| PAT-4xxx | patch | stale (4001) |
| REC-5xxx | matching | overflow (5003), exclusivity (5004), stale run (5005) |
| RES-6xxx | resources | memory (6001), queue full (6002), dataset busy (6003), disk |
| EXP-7xxx | export | destination (7001), verify (7002), cell limit (7003), stale plan (7004) |
| STO-8xxx | storage | corrupt, newer schema, locked |
| INT-9xxx | internal | panic (9001), invariant violated (9002) |

Data problems in rows are **findings, not errors**. An internal error never produces a partial result.

## Observability
- `tracing` JSON logs, daily rotation, 14 days.
- Fields: correlation id, task id, stage, counts, durations, error code. Never values.
- Task metrics: rows/s per stage, peak RSS, partition sizes.
- Diagnostic report (user-triggered, shown before saving): versions, OS, error codes, metrics, capability report. No workbook content.
