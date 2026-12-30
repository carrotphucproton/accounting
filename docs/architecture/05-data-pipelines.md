# 05. Data Processing Pipelines

## 1. Import
Source: [`import-flow.mmd`](../diagrams/import-flow.mmd)

```mermaid
sequenceDiagram
  actor U as Accountant
  participant UI as ui
  participant D as acc-desktop
  participant A as acc-app
  participant I as acc-ingest
  participant E as acc-engine
  participant S as acc-store
  U->>UI: Import files
  UI->>D: import_pick_files()
  D->>D: Native file dialog
  D-->>UI: FileTicket list (no raw paths accepted from UI)
  UI->>D: import_start(tickets)
  D->>A: ImportUseCase
  A-->>UI: TaskId
  loop each file
    A->>I: guard(file): size, magic, zip limits, encryption
    alt rejected
      I-->>A: IngestError
      A->>S: audit ImportRejected
    else accepted
      I->>I: copy to sources/, SHA-256 of the copy
      I->>I: stream sheets: values, formulas, styles
      I-->>A: RawWorkbook + ParseReport
      A->>E: detect header and schema
      E-->>A: TableProposal with evidence
      A->>S: commit source, sheets, preview (task 1 ends)
      A-->>UI: proposal and preview
      U->>UI: confirm header row, column types
      UI->>D: import_confirm(spec)
      A->>I: reparse private copy (task 2)
      A->>E: build Dataset, profile
      A->>E: check row accounting invariant
      A->>S: one transaction: dataset, chunks, audit
    end
  end
  A-->>UI: task finished, per-file status
```

1. **Guard:** regular file, size limit (default 200 MB), magic bytes agree with type, ZIP entry count, uncompressed size and ratio limits, encrypted package rejected.
2. **Copy then hash:** parse only the private copy, so the file cannot change between hashing and parsing.
3. **Parse:** sheets including hidden ones; date system; values, formulas, formats, merged regions. Any sheet failure marks the import Incomplete and blocks its datasets until the user acknowledges. A truncated sheet is never used.
4. **Header and schema:** proposals with evidence; the user confirms.
Import is **two tasks**. The first parses, stores source and worksheet records plus a preview, and ends. After the user confirms, the second reparses the private copy and builds the dataset. No job waits for a person.

5. **Row accounting:** `used_range_rows = header + title + blank + total + data`. `TotalRow` detection (e.g. "Tổng cộng") is a proposal shown to the user; excluded rows are listed, never dropped.
6. **Commit:** one transaction per task. Cancel or crash leaves nothing.

Same file hash imported twice: warn and reuse or create a second dataset by choice.

## 2. Data quality
Source: [`data-quality-flow.mmd`](../diagrams/data-quality-flow.mmd)

```mermaid
sequenceDiagram
  actor U as Accountant
  participant UI as ui
  participant A as acc-app
  participant E as acc-engine
  participant S as acc-store
  U->>UI: Run inspection (rule set)
  UI->>A: quality_run(dataset, ruleset)
  A->>S: load dataset revision N
  A->>E: profile columns
  A->>E: run rules in dependency order
  E->>E: missing, duplicate, format, type checks
  E->>E: anomaly detectors (never errors)
  E-->>A: Findings with evidence, severity, status per rule
  A->>E: derive suggestions for correctable findings
  E-->>A: Proposed patch sets
  A->>S: save run, findings, suggestions, audit
  A-->>UI: summary counts
  UI->>A: findings_page(filter, cursor)
  A-->>UI: page with cell references
```

Profile first (rules may read profiles), then rules in topological order. Each rule reports `Ran`, `Skipped(reason)` or `Errored`. See file 07.

## 3. Reconciliation
Source: [`reconciliation-flow.mmd`](../diagrams/reconciliation-flow.mmd)

```mermaid
sequenceDiagram
  actor U as Accountant
  participant UI as ui
  participant A as acc-app
  participant E as acc-engine
  participant S as acc-store
  U->>UI: Map columns, set passes and tolerances
  UI->>A: recon_validate_config(config)
  A->>E: type and completeness checks
  E-->>UI: errors or accepted config
  UI->>A: recon_start(config)
  A->>S: pin revisions of A and B
  A->>E: normalize keys and compare fields
  E->>E: mark Invalid and Excluded
  E->>E: build guard-key index over all rows
  E->>E: group stage (all members, sum check)
  loop each pass, most specific first
    E->>E: group open records by key
    E->>E: unique under pass and guard key gives pair
    E->>E: otherwise Ambiguous and locks
  end
  E->>E: contradiction check across identity passes
  E->>E: fuzzy candidates for remaining (Potential only)
  E->>E: remaining open become Unmatched
  A->>E: validate invariants
  alt invariant violated
    A->>S: mark run Failed, keep diagnostics
  else valid
    A->>S: save run atomically
  end
  A-->>UI: summary
  U->>UI: resolve Ambiguous, Potential, Conflict
  UI->>A: recon_decide(decision, expected hashes)
  A->>E: revalidate exclusivity
  A->>S: append decision and audit
```

See file 06. The group stage runs before pairwise passes.

## 4. Suggestions and patches
Source: [`patch-flow.mmd`](../diagrams/patch-flow.mmd)

```mermaid
sequenceDiagram
  actor U as Accountant
  participant UI as ui
  participant A as acc-app
  participant E as Patch Management
  participant S as acc-store
  A->>S: suggestion (Proposed) with evidence
  U->>UI: review before and after
  alt reject
    UI->>A: suggestion_reject(id, reason)
    A->>S: status Rejected + audit
  else accept or edit
    UI->>A: suggestion_accept(id, edited_value?)
    A->>E: check preconditions (cell hash, type, rule version)
    alt stale
      E-->>UI: PAT-4001, nothing applied
    else valid
      E-->>A: applied patch set + inverse
      A->>S: one transaction: patch, revision+1, audit, mark runs stale
      A-->>UI: new revision
    end
  end
  U->>UI: Undo
  UI->>A: patch_undo(dataset)
  A->>E: apply inverse with preconditions
  A->>S: append revert patch + audit
  U->>UI: Redo
  UI->>A: patch_redo(dataset)
  A->>S: append reapply patch + audit
```

See file 08.

## 5. Export
Source: [`export-flow.mmd`](../diagrams/export-flow.mmd)

```mermaid
sequenceDiagram
  actor U as Accountant
  participant UI as ui
  participant D as acc-desktop
  participant A as acc-app
  participant X as acc-export
  participant S as acc-store
  U->>UI: Export run
  UI->>D: export_pick_destination()
  D-->>UI: DestinationTicket
  UI->>A: export_plan(scope, options)
  A->>S: load data, check invariants, stale flag
  A->>X: build ExportPlan (sheets, limits, losses)
  X-->>UI: planId and lossy items to acknowledge
  U->>UI: acknowledge
  UI->>A: export_start(planId, ticket, acknowledgements)
  A->>S: recheck revisions and decision sequence
  A->>X: write to temporary file
  X->>X: reopen with reader, compare manifest
  alt verification fails
    X-->>A: EXP-7002, delete temporary file
  else verified
    X->>X: atomic rename, never over a source file
    A->>S: audit ExportCompleted with SHA-256
    A-->>UI: path and summary
  end
```

| Sheet | Content |
|---|---|
| Summary | counts and amount totals per outcome, per side; stale/incomplete warnings |
| Matched, Pending review, Conflicts, Ambiguous, Potential, Unmatched, Invalid, Excluded | one row per record: source file, hash, sheet, row, cell addresses of key and compare values, group id, partner rows, match kind, pass id and rule versions, review state, reason, flags |
| Quality issues, Suggestions | with status |
| Audit | run id, engine and rule versions, decisions |
| Limitations | what was not preserved |

- An export plan is bound to dataset revisions and decision sequence. `export_start` rechecks them and fails with EXP-7004 if anything changed.
- Export scope is a reconciliation run, a run group, or a quality run.
- Over 1,048,575 data rows: split sheets, manifest records the split.
- Text over 32,767 characters: cannot fit a cell; export fails with EXP-7003 and names the cell.
- Numbers with more than 15 significant digits and all `Code` values: written as text.
- Money columns: number cells; totals are written as values, not formulas.
- Verification: reopen with calamine, compare row counts per sheet, cell type and value digest per column against the plan. The writer and reader are different libraries, but verification does not prove Excel renders it identically.
