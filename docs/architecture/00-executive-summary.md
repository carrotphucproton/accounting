# 00. Executive Summary and Product Scope

## Summary
An offline Windows desktop application that imports accounting workbooks, inspects data quality, reconciles records, lets a human review uncertain cases, and exports new verified workbooks.

**Shape:** one process, modular monolith. Tauri 2 shell, React/TypeScript UI, Rust core. One custom typed columnar model in memory, SQLite for persistence. No Python, no DuckDB, no Polars, no AI in the MVP.

**Three guarantees the whole design serves**
1. Source files are never written to.
2. Every input row ends in exactly one explicit outcome.
3. Nothing uncertain is confirmed without a human decision.

## MVP scope
| In | Out (later or never) |
|---|---|
| Import `.xlsx`, `.xlsm` (macros ignored, never run) | Editing source workbooks |
| `.xlsb`, `.xls` behind a "limited fidelity" warning, after experiment X-03 | Formula evaluation |
| One table per confirmed region; multiple sheets and files | Charts, pivots, macros preservation |
| Reference-vs-other reconciliation: A vs B1, B2, ... | Simultaneous N-way graph matching |
| 1:1 and controlled 1:N | N:M auto matching |
| Deterministic rules and declarative user rules | Scripted user rules |
| Export new `.xlsx` | CSV/PDF export |
| Vietnamese UI | Cloud sync, multi-user, accounts |
| | AI assistance, OCR, e-invoice XML |

No accounting regime, chart of accounts or tax rule is built in. Such content changes over time and needs a named domain owner before it is shipped as rules.

## Assumed users and hardware
Accountant, not a developer. Windows 10/11, 4 cores, 8 GB RAM, SSD. Targets to validate (not promises): 200,000 rows x 20 columns per table.

## Reading order for a coding agent
`../agent/AGENT_RULES.md`, then `../agent/MODULE_CONTRACTS.md`, then `../agent/IMPLEMENTATION_PLAN.md`, then the architecture file relevant to the task.
