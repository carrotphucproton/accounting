# TESTING_REQUIREMENTS
Strategy and T-cases: ../architecture/13-testing-strategy.md.

## Every change
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, frontend typecheck, lint, tests.
- New behaviour has a test that failed before the change.

## By area
| Area changed | Also required |
|---|---|
| reconcile, normalize, decisions | property tests I1-I11, differential, golden |
| reader, guard | fixtures, fuzz 10 minutes |
| patch, store | inverse property, kill tests, migration from previous schema |
| export | reread verification, formula-injection case |
| IPC | schema drift check, invalid-input tests |

## Nightly
Long property runs, fuzzing, performance and memory with a regression threshold of 20%, cargo-audit, cargo-deny.

## Forbidden
Sleeping to fix flakiness; approximate equality for amounts; auto-updating snapshots; real customer data in the repository.
