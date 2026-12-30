# IMPLEMENTATION_PLAN
Do tasks in order. Phase details: ../architecture/16-implementation-roadmap.md.

| Task | Content | Needs | Done when |
|---|---|---|---|
| P0.1-P0.8 | experiments X-01..X-08 | - | written pass/fail each; human approves ADRs |
| P1.1 | workspace, CI, dependency-graph check, lints | P0 | CI fails on a forbidden edge |
| P1.2 | acc-model | P1.1 | round trip and hash tests |
| P1.3 | store, migrations, audit chain, lock file, verification on open with read-only fallback, audit head | P1.2 | kill and tamper tests |
| P1.4 | task orchestrator, logging | P1.3 | cancel and panic tests |
| P1.5 | file guard and readers | P1.2 | T13, T14, fuzz targets |
| P1.5b | typed write API: every data change must carry an audit event at the type level, not by convention | P1.4 | compile-fail test without audit; store tests |
| P1.6 | header proposal, dataset build, dataset persistence (save_dataset, load_view, paged dataset_page), full AuditEvent enum | P1.5, P1.5b | row accounting; T02, T05, T17; reopen loads same dataset |
| P1.7 | thin IPC + import preview UI | P1.4, P1.6 | E2E import and reopen |
| P2.1 | normalization | P1.6 | T01, T03-T07, T12 |
| P2.2 | profiling, rule engine, built-in rules | P2.1 | rule fixtures |
| P2.3 | declarative user rules, suggestions | P2.2 | fuzz rule JSON |
| P3.1 | naive reference reconciler (test only) | P2.1 | hand cases |
| P3.2 | mapping and config validation | P2.1 | T16 |
| P3.3 | validate_run, before the engine | P3.2 | mutated results caught |
| P3.4 | exact/composite passes | P3.3 | T08, T09, differential |
| P3.5 | group matching, contradiction check | P3.4 | T10, T11, T23-T25 |
| P3.5b | run group and cross_check | P3.5 | T27, I11 |
| P3.6 | fuzzy candidates | P3.4 | never confirms |
| P3.7 | golden gate and performance | P3.5 | zero false auto matches |
| P4.1 | patch engine | P3 | T19, T20 |
| P4.2 | decisions and review API | P4.1 | exclusivity, transition table, T26 |
| P5.1 | export plan and writer | P4 | T22 |
| P5.2 | verification, atomic publish, project backup (online DB backup + zipped sources/) | P5.1 | T21, T28, kill test; restore verified |
| P6.1 | full UI | P5 | UI state tests, E2E |
| P6.2 | offline installer, parallel run | P6.1 | MVP criteria |

P3.1 should be written in a separate session from P3.4 so the oracle does not copy the engine's mistakes.
