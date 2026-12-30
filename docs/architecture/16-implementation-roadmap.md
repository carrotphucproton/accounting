# 16. Implementation Roadmap, Risks and Unknowns

Order is strict: each phase exits before the next. No AI before Phase 7. No durations are given; they depend on team and results of Phase 0.

| Phase | Objective and modules | Depends on | Deliverables | Acceptance / exit | Tests | Main risk |
|---|---|---|---|---|---|---|
| 0 Validation | prove X-01..X-08 | none | spike code (discarded), report, updated ADRs | every experiment has a pass/fail answer | spikes | reader limits |
| 1 Foundation | M08, M05, M06, M10, M25, M23, M04, M26 | 0 | import with provenance, reopen | T02, T05, T13, T14 pass; row accounting holds | unit, fuzz, recovery | header detection |
| 2 Quality | M09, M12, M13, M14, M21 (proposals only) | 1 | profiles, findings | T03-T07 pass; incomplete never shown clean | unit, property | locale parsing |
| 3 Reconciliation | M11, M15-M20 | 2 | runs, proofs, validator | I1-I11, T23-T27, T08-T12, T16-T18; zero false auto matches on golden | property, differential, golden, perf | wrong confirmations |
| 4 Review | M19 decisions, M22, M23 views | 3 | review, patches, undo/redo | T19, T20 | property, recovery | stale data |
| 5 Export | M07, M24 | 4 | verified workbooks | T21, T22; opens in Excel | verification, manual | fidelity expectations |
| 6 Desktop product | M01, M02 complete, installer | 5 | full UI, offline installer | MVP criteria (file 13) | E2E, usability | review UX errors |
| 7 Advanced | adapters, matching, M27 | MVP released | per proposal | new ADR each | as relevant | scope growth |

A thin IPC and UI slice (import preview) is built in Phase 1 so integration problems surface early; Phase 6 completes the product.

## Technical assumptions to validate
| ID | Experiment | Pass condition | If it fails |
|---|---|---|---|
| X-01 | calamine values, formulas, cached values, formats on 30+ real-world shaped files | agrees with openpyxl and Excel on values and date detection | second metadata pass over OOXML |
| X-02 | hidden rows/columns, sheet visibility, merged regions | all detected, or gap documented | own sheet XML pass |
| X-03 | .xls and .xlsb incl. Vietnamese text | values and dates correct | drop the format from MVP |
| X-04 | time and memory at 200k x 20 and 1M x 20 | targets in file 09 | lower limits or ADR-04 |
| X-05 | f64 to Decimal conversion on amount corpus | no visible-value mismatch | own decimal parsing from XML text |
| X-06 | IPC type generation and paging latency | under 200 ms page | change tool or page size |
| X-07 | hostile file corpus | no crash, no unbounded memory | child-process ingestion |
| X-08 | offline install on clean Windows 10 and 11 | app starts with no network | bundle fixed WebView2 runtime |

## Risks
| Risk | Mitigation |
|---|---|
| False positive match | uniqueness, contradiction check, validator, golden gate |
| Too many Ambiguous results annoy users | per-key uniqueness report, review ergonomics; never loosen safety to fix |
| Precision already lost in the source | detect and warn |
| Users expect original formatting | state limitations before export |
| Domain rules wrong or outdated | no built-in regime rules without a domain owner |
| Shared one-OS-account PC | audit shows "user", not identity |
| Unencrypted project folder | disk encryption guidance |
