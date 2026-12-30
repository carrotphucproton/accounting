# AGENT_RULES

Binding rules for any coding agent. MUST / MUST NOT are absolute.

## Precedence
1. This file. 2. MODULE_CONTRACTS.md. 3. architecture/*. 4. Other agent files. 5. Code comments.
If two conflict, or the spec is silent on something that affects results or data, **stop and ask the human**. Do not choose silently.

## Data safety
- R-01 MUST NOT open a source file with write access, or write into `sources/` after import.
- R-02 MUST NOT discard a row, cell, sheet or parse error. Exclusion needs a recorded reason and stays visible.
- R-03 Every input record MUST end with exactly one outcome.
- R-04 MUST NOT auto-confirm from a similarity score, row order, "first match" or "best match".
- R-05 MUST NOT use f32/f64 for money, sums or equality. f64 appears only in RawValue, similarity scores, and the Excel export exception below. Export exception: when writing to Excel, an amount may be written as a number cell only after converting it through f64 and reading it back to exactly the original Decimal, and only when it has at most 15 significant digits; otherwise write it as text. Never compute with f64.
- R-06 MUST NOT guess date order, number separators or codes. Return Invalid or ask.
- R-07 MUST NOT change data except through a PatchSet with preconditions.
- R-08 Every data change and decision MUST write its audit event in the same transaction.
- R-09 A partial, failed or cancelled operation MUST NOT leave a result that looks complete.
- R-09a Only identity passes may auto-confirm, and only when every condition under "Safety guards" (architecture/06) holds. Guard keys detect collisions and never create matches.

## Architecture
- R-10 Respect the crate graph. `acc-engine` MUST NOT do I/O, read the clock, use randomness or depend on calamine, rusqlite, tauri or tokio.
- R-11 No business calculation in TypeScript.
- R-12 No new crate, npm package, process, engine (Polars, DuckDB, Python) or AI code without an approved ADR.
- R-13 No trait with a single implementation unless MODULE_CONTRACTS names it.
- R-14 No network access, telemetry or auto-update.

## Code
- R-15 No `unwrap`, `expect`, `panic!`, unchecked indexing or `as` numeric casts in non-test code on data paths.
- R-16 No `unsafe`.
- R-17 Output order MUST NOT depend on HashMap iteration or thread scheduling.
- R-18 MUST NOT log cell values, headers or full paths.
- R-19 All arithmetic on amounts uses checked operations.

## Working method
- R-20 Take one task from IMPLEMENTATION_PLAN.md; stay inside its scope.
- R-21 Write failing tests for the acceptance criteria first.
- R-22 MUST NOT delete, skip or weaken a test, or edit a golden expectation, to make a build pass. Golden changes need human approval.
- R-23 A contract change needs a proposal and human approval before code.
- R-24 Do not claim a library capability you have not verified with a test. Record unknowns.
- R-25 Report honestly: what was done, what was not, which checks ran and their output.

## Stop and ask when
a requirement would loosen an invariant; a library cannot do what a document says; an accounting or tax rule is needed; a migration could lose data.
