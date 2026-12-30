# 11. Storage and Project Management

## Layout
```
MyProject/
├─ project.db          (+ -wal, -shm while open)
├─ sources/<sha256>    read-only private copies
├─ exports/
├─ backups/
└─ tmp/
```
The database stores the original path and name for information only. Reopen never depends on the original file.

## Schema (core tables)
```sql
CREATE TABLE source_file(id TEXT PRIMARY KEY, sha256 BLOB NOT NULL, name TEXT, origin_path TEXT,
  size INTEGER, format TEXT, parser_version TEXT, status TEXT, parse_report TEXT);
CREATE TABLE worksheet(id TEXT PRIMARY KEY, file_id TEXT REFERENCES source_file, name TEXT, idx INTEGER, hidden INTEGER);
CREATE TABLE dataset(id TEXT PRIMARY KEY, sheet_id TEXT REFERENCES worksheet, region TEXT, spec TEXT,
  base_hash BLOB NOT NULL, row_count INTEGER, head_revision INTEGER NOT NULL DEFAULT 0);
CREATE TABLE data_column(id TEXT PRIMARY KEY, dataset_id TEXT REFERENCES dataset, source_col INTEGER, header TEXT, spec TEXT);
CREATE TABLE column_chunk(column_id TEXT, chunk_no INTEGER, data BLOB, checksum BLOB, PRIMARY KEY(column_id,chunk_no));
CREATE TABLE row_record(dataset_id TEXT, row_id INTEGER, source_row INTEGER, row_class TEXT, reason TEXT, PRIMARY KEY(dataset_id,row_id));
CREATE TABLE patch_set(id TEXT PRIMARY KEY, dataset_id TEXT, revision INTEGER, kind TEXT, origin TEXT, reverts TEXT,
  UNIQUE(dataset_id,revision));
CREATE TABLE patch_op(patch_set_id TEXT REFERENCES patch_set, seq INTEGER, body TEXT, PRIMARY KEY(patch_set_id,seq));
CREATE TABLE quality_run(id TEXT PRIMARY KEY, dataset_id TEXT, revision INTEGER, ruleset_hash BLOB, status TEXT);
CREATE TABLE finding(id TEXT PRIMARY KEY, run_id TEXT, rule_id TEXT, rule_version INTEGER, severity TEXT, body TEXT);
CREATE TABLE suggestion(id TEXT PRIMARY KEY, run_id TEXT, status TEXT, origin TEXT, body TEXT, patch_set_id TEXT);
CREATE TABLE recon_run(id TEXT PRIMARY KEY, config TEXT, config_hash BLOB, engine_version TEXT, status TEXT, result_hash BLOB);
CREATE TABLE recon_input(run_id TEXT, side TEXT, dataset_id TEXT, revision INTEGER, PRIMARY KEY(run_id,side));
CREATE TABLE match_group(id TEXT PRIMARY KEY, run_id TEXT, outcome TEXT, kind TEXT, state TEXT, proof TEXT, diffs TEXT);
CREATE TABLE match_member(run_id TEXT, side TEXT, row_id INTEGER, group_id TEXT, outcome TEXT NOT NULL,
  reason TEXT, flags TEXT,
  PRIMARY KEY(run_id,side,row_id));               -- one row per input record: I1 and I4
CREATE TABLE candidate(run_id TEXT, a_row INTEGER, b_row INTEGER, score REAL, signals TEXT);
CREATE TABLE review_decision(seq INTEGER PRIMARY KEY, run_id TEXT, body TEXT);
CREATE TABLE ruleset(hash BLOB PRIMARY KEY, body TEXT NOT NULL);
CREATE TABLE run_group(id TEXT PRIMARY KEY, reference_dataset TEXT, created_seq INTEGER);
CREATE TABLE run_group_member(group_id TEXT REFERENCES run_group, run_id TEXT REFERENCES recon_run, PRIMARY KEY(group_id,run_id));
CREATE TABLE run_diagnostic(run_id TEXT, kind TEXT, body TEXT);          -- skipped blocks etc.
CREATE TABLE rejection(a_ref TEXT, b_ref TEXT, a_match_hash BLOB, b_match_hash BLOB, decision_seq INTEGER);
CREATE TABLE audit_event(seq INTEGER PRIMARY KEY, at TEXT, type TEXT, body TEXT, prev_hash BLOB, hash BLOB);
CREATE TABLE audit_head(singleton INTEGER PRIMARY KEY CHECK(singleton=1), seq INTEGER NOT NULL, hash BLOB NOT NULL);
CREATE TABLE task(id TEXT PRIMARY KEY, kind TEXT, state TEXT, error TEXT, metrics TEXT);
CREATE TABLE setting(key TEXT PRIMARY KEY, value TEXT);
```
`PRAGMA foreign_keys=ON; journal_mode=WAL; synchronous=FULL`. Triggers reject UPDATE and DELETE on `audit_event`.

## Policies
| Topic | Policy |
|---|---|
| Redundancy | values stored once as base chunks; patches store deltas; normalized values recomputed |
| Network drives | refuse or warn: SQLite WAL is not safe on network filesystems |
| Single instance | lock file; second open is refused |
| Migrations | forward-only, numbered, transactional, automatic backup first; newer schema is refused |
| Backup | SQLite online backup API plus `sources/`, zipped |
| Recovery | `integrity_check`, chunk checksums, audit chain verification on open; failure opens read-only |
| Retention | user deletes runs or whole project; purge is audited; no automatic deletion |
| Settings | app settings in %APPDATA%; project rules and mappings in project.db |

## Reproducibility
A run is reproducible from: source hashes, parser version, table specs, patch revisions, config, rule set, engine version. `result_hash` covers outcomes and groups (not timestamps or random ids). Reproduction with a different engine version is compared and reported, not assumed equal. Review decisions are replayed separately.

## SQLite vs DuckDB
SQLite owns persistence: transactions, constraints, small updates, maturity. DuckDB is not used.
