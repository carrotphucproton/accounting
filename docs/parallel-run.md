# Parallel run checklist (MVP acceptance)

The application is not accepted for accounting use until an accountant runs it on
at least three closed periods and every difference is explained. This checklist is
the required record; a completed sheet is a release gate, not a test fixture.

## Preconditions

- Use copies of real workbooks with written permission; never commit customer data.
- Pseudonymise consistently if the workbook leaves the accountant's machine.
- Run on a clean Windows 10/11 machine with networking disabled.
- Record the installer SHA-256 from `dist/SHA256SUMS.txt`.
- Run on both the existing process and the offline app; preserve source hashes.

## Per-period steps

1. Record source file hashes before and after the run (must be unchanged).
2. Import each workbook, confirm table regions/headers/column types, and note every
   parse warning or invalid cell.
3. Run quality rules; review each finding and suggestion.
4. Run reconciliation for the period; record outcome counts per side and pass/rule
   versions.
5. Review every Pending review, Conflict, Ambiguous and Potential row; never bulk
   confirm risky outcomes.
6. Export the verified workbook; confirm the app reports reread verification success.
7. Reopen the exported workbook in Excel on the disconnected machine and check that
   text starting with `=` stayed text and long identifiers stayed text.
8. Close the project, reopen it, run backup/restore once, and record the restore result.
9. List every difference from the accountant's existing result and who resolved it.

## Result template

| Item | Expected | Observed | Resolution | Reviewer | Date |
|---|---|---|---|---|---|
| Period 1 | | | | | |
| Period 2 | | | | | |
| Period 3 | | | | | |
| Source hashes unchanged | yes | | | | |
| Zero false auto-confirmed | yes | | | | |
| Export reread + Excel open | yes | | | | |
| Backup/restore | yes | | | | |
| Windows 10 offline install | yes | | | | |
| Windows 11 offline install | yes | | | | |

## Current release status

Phase 0 X-08 remains **BLOCKED** on this Linux development machine: no clean
Windows 10/11 host was available to install the NSIS package with networking
disabled. A real parallel run has not been performed; do not treat automated tests
as accountant sign-off. See `docs/mvp-readiness.md`.
