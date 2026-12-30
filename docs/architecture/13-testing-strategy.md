# 13. Testing Strategy

Passing tests show that known cases behave. They do not prove the application is safe for accounting. Release also needs a parallel run by an accountant on real, closed periods.

| Level | Scope | Tool |
|---|---|---|
| Unit | pure functions per module | cargo test, Vitest |
| Integration | ingest to store to engine to export on fixtures | cargo test |
| End to end | packaged app main flows | WebDriver (tauri-driver) |
| Property | invariants I1-I10, patch inverse, normalization idempotence | proptest |
| Fuzz | file guard, reader, normalizers, rule JSON | cargo-fuzz |
| Regression | every bug gets a fixture first | CI |
| Differential | reader vs openpyxl; engine vs a naive O(n*m) reference model written independently | CI only |
| Golden | anonymised workbooks with expert-approved results | snapshot diff, reviewed by a human |
| Performance, memory | targets in file 09 | criterion, peak RSS harness |
| Recovery | kill during import, patch, run, export, migration | harness |
| Export verification | reread, plus manual open in Excel per release | checklist |

## Required cases
| ID | Case | Expected |
|---|---|---|
| T01 | `007` text vs `7` | distinct unless zero-strip pass enabled, then Normalized |
| T02 | numeric cell formatted `000000` | display text recovered in xlsx |
| T03 | 0.1 + 0.2 amounts vs 0.3 | equal |
| T04 | 17-digit identifier stored as number | Q-PRECISION, not trusted |
| T05 | serial 59, 60, 61; 1904 workbook | correct dates; 60 Invalid |
| T06 | `03/04/2026` without declared pattern | user must choose |
| T07 | Empty vs "" vs space | Missing with distinct traces |
| T08 | duplicate keys 2 vs 1 | Ambiguous, nothing paired |
| T09 | exact unique pair, second record equal after normalization | Ambiguous |
| T10 | two identity passes point to different partners | demoted to Ambiguous |
| T11 | 1:3 group sums right / off by 1 | GroupMatched / Conflict |
| T12 | composed vs decomposed Vietnamese | match as Normalized or Exact per profile, raw preserved |
| T13 | formula with and without cache | value+flag / Invalid |
| T14 | truncated, wrong magic, encrypted, bomb | specific ING code, nothing committed |
| T15 | 200k rows | within budget or RES refusal |
| T16 | missing mapped column; type mismatch | config rejected |
| T17 | total row in data | listed Excluded, counted |
| T18 | random pipeline | conservation holds |
| T19 | apply, undo, redo | hashes return exactly |
| T20 | stale suggestion | PAT-4001, no change |
| T21 | export then reread | manifest equal |
| T22 | text `=HYPERLINK(...)` | exported as text |
| T23 | group rule on, keys `HD01` vs `HD01` + `hd01 ` | Ambiguous, no one-row "group" |
| T24 | group with a third line under a loose key | all lines included, never a partial auto group |
| T25 | numeric 7 (lost zeros) vs text `7` | not auto-confirmed |
| T26 | rejected pair, unrelated cell patched, rerun | still not auto-confirmed |
| T27 | one A invoice present in B1 and B2 | DoubleClaim |
| T28 | export plan, then undo, then start | EXP-7004 |

## Golden datasets
1. Get written permission; work on a copy on the owner's machine.
2. Pseudonymise with a keyed, consistent mapping across all files, preserving length, leading zeros, character classes, accents, whitespace defects and collisions.
3. Replace amounts consistently, preserving equality, differences and group sums (e.g. one integer factor per dataset; this is weak anonymisation, so keep the set private).
4. Scrub sheet names, comments, document properties, hidden sheets, cached values, external links; rebuild the file and inspect the XML.
5. Keep structural quirks. Where rebuilding destroys a quirk, hand-craft a fixture.
6. An accountant labels expected outcomes before the engine is run on it.

## MVP acceptance criteria
1. All invariants hold in property tests (at least 10,000 cases in nightly CI) and on every golden set.
2. **Zero false auto-confirmed matches** on golden sets. Any one blocks release.
3. Source file hashes unchanged after the whole E2E suite.
4. No silent loss: every row visible in an outcome or row class.
5. Every exported result row traces to file, sheet, row.
6. All T-cases (T01-T28) pass; fuzzers run 8 hours without crash.
7. Performance targets met or revised in writing.
8. Works with networking disabled.
9. Parallel run with one accountant on at least 3 closed periods, differences explained.
