# 17. Architectural Self-Review and Final Summary

An independent reviewer read the first draft. These defects were found and corrected. The corrections have **not** been re-reviewed independently and nothing has been executed against code.

| # | Problem in first draft | Correction |
|---|---|---|
| 1 | a 1:1 collision could pass through the group branch | separate group stage needing 2+ rows |
| 2 | uniqueness depended on configuration; any pass could auto-confirm | fixed guard key; identity-only auto-confirm |
| 3 | partial groups possible | group takes all guard-key rows |
| 4 | lost leading zeros and float artifacts reached matching | flags block auto-confirm; 15-digit rounding |
| 5 | validator could not catch 1-3; candidate selection asymmetric | independent recheck; symmetric top-K |
| 6 | unreviewed pairs counted as Matched | PendingReview outcome |
| 7 | decisions lacked write path and transitions | transition table, Tx methods |
| 8 | rejections lost on rerun | rejections are run input |
| 9 | multi-file comparison undesigned | run group, DoubleClaim |
| 10 | stale data could be decided or exported | stale marking for all patches; bound export plan |
| 11 | schema lacked reasons, rule sets, diagnostics | tables and columns added |
| 12 | missing IPC commands | added |
| 13 | import job waited for the user | two tasks |
| 14 | module deps contradicted crate graph; stray error codes | aligned |
| 15 | export lacked traceability columns; no self-review | added |

## Residual weaknesses
- The guard key will mark some distinct codes Ambiguous (for example `001` and `1` in one column). Measure the rate on golden data before changing anything.
- The group rule assumes all lines of a group carry the same key; lines with mistyped keys surface as Conflict or Unmatched.
- A parser abort can still close the app (single process).
- The audit chain is tamper evident only; data is not encrypted by the app.
- Library behaviour beyond the two facts in file 02 is unverified until X-01 to X-08.
- Domain assumptions (tax-id shape, total-row wording, invoice key fields) need an accountant's confirmation.

## Final summary
One offline Rust process with a pure deterministic engine, SQLite persistence, immutable sources with a patch overlay, conservative matching with proofs, and verified new-file exports. Build order: validate, foundation, quality, reconciliation, review, export, product. See file 16 for risks and unknowns, file 13 for acceptance criteria.
