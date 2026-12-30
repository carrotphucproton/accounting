# 02. High-Level Architecture, Stack and Repository

## Style
Modular monolith with ports only where replacement is real: workbook reading, persistence, export. No event bus, no plugin system, no microservices.

Source: [`container-architecture.mmd`](../diagrams/container-architecture.mmd)

```mermaid
flowchart TB
  subgraph proc["One desktop process (Tauri 2)"]
    subgraph wv["WebView"]
      ui["ui: React + TypeScript"]
    end
    subgraph core["Rust core"]
      desk["acc-desktop: IPC, dialogs, events"]
      appl["acc-app: use cases, task orchestrator"]
      ing["acc-ingest: workbook adapters"]
      eng["acc-engine: pure deterministic logic"]
      store["acc-store: repositories, audit"]
      exp["acc-export: writer and verifier"]
    end
  end
  files[("Source .xlsx .xlsm .xlsb .xls")]
  db[("project.db")]
  blobs[("sources/ (content addressed)")]
  out[("exports/")]
  ui -->|"invoke: typed commands"| desk
  desk -->|"events: progress, state"| ui
  desk --> appl
  appl --> ing
  appl --> eng
  appl --> store
  appl --> exp
  ing --> files
  ing --> blobs
  store --> db
  exp --> out
```

Source: [`component-architecture.mmd`](../diagrams/component-architecture.mmd)

```mermaid
flowchart LR
  subgraph app["acc-app"]
    orch["Task Orchestrator"]
    uc["Use cases"]
  end
  subgraph ingest["acc-ingest"]
    guard["File Guard"] --> reader["Excel Reader"] --> build["Table Builder"]
  end
  subgraph engine["acc-engine (no I/O)"]
    schema["Schema Detection"]
    prof["Profiling"]
    map["Column Mapping"]
    norm["Normalization"]
    rules["Rule Engine + Quality"]
    recon["Reconciliation"]
    valid["Result Validator"]
    sugg["Suggestion"]
    patch["Patch Management"]
  end
  subgraph io["adapters"]
    store["Project Storage"]
    audit["Audit"]
    exporter["Export + Verify"]
  end
  uc --> orch
  orch --> guard
  build -->|"Dataset"| schema
  schema -->|"TableSpec"| prof
  map -->|"MappingSpec"| norm
  norm -->|"NormalizedView"| rules
  norm -->|"NormalizedView"| recon
  recon -->|"RunResult"| valid
  rules -->|"Findings"| sugg
  sugg -->|"proposed PatchSet"| patch
  uc --> schema
  uc --> map
  uc --> rules
  uc --> recon
  uc --> patch
  uc --> store
  store --> audit
  uc --> exporter
```

Source: [`module-dependency.mmd`](../diagrams/module-dependency.mmd)

```mermaid
flowchart TB
  ui["ui"] -.->|"generated types + IPC"| desk["acc-desktop"]
  desk --> app["acc-app"]
  app --> ingest["acc-ingest"]
  app --> engine["acc-engine"]
  app --> store["acc-store"]
  app --> export["acc-export"]
  ingest --> model["acc-model"]
  engine --> model
  store --> model
  export --> model
  app --> model
```

Source: [`deployment.mmd`](../diagrams/deployment.mmd)

```mermaid
flowchart TB
  build["CI build: locked deps, audit, tests"] -->|"signed installer"| inst["Offline installer<br/>includes WebView2 offline runtime"]
  subgraph pc["Windows 10/11 office PC"]
    exe["App binary (Rust + bundled SQLite)"]
    wv["WebView2"]
    cfg[("%APPDATA% settings, logs")]
    proj[("User-chosen project folders")]
  end
  inst -->|"install from USB or LAN share"| exe
  exe --> wv
  exe --> cfg
  exe --> proj
```

## Ownership
| Data | Single writer | Readers |
|---|---|---|
| Source copy | acc-ingest | ingest, export verifier |
| Dataset (base) | acc-ingest via acc-store, immutable after commit | engine |
| Patches, revisions | patch module via acc-store | engine, export |
| Runs, findings, decisions | acc-app via acc-store | UI (paged) |
| Audit events | audit module, inside the same transaction as the change | UI, export |
| View state (filters, selection) | ui | ui |

## Technology stack
| Area | Choice | Status |
|---|---|---|
| Shell | Tauri 2 | adopt |
| UI | React, TypeScript strict, TanStack Query/Table/Virtual, Zustand | adopt |
| Core | Rust stable, pinned toolchain | adopt |
| Read | calamine >= 0.40 | adopt, validate (X-01) |
| Write | rust_xlsxwriter | adopt (writes new files only) |
| Numbers | rust_decimal | adopt, validate range (X-05) |
| Persistence | SQLite via rusqlite (bundled) | adopt |
| Parallelism | Rayon; Tokio only as Tauri's runtime | adopt |
| Fuzzy | strsim | adopt |
| Polars, Arrow, DuckDB | not in MVP | see ADR-04/06 |
| Python | not shipped; allowed in CI as a differential-test oracle | see ADR-01 |

### Verified library facts (checked 2026-12-30; pin versions and re-check)
- calamine is read-only, reads formulas and merged regions, and offers `worksheet_style()` (number formats and more) for XLSX only: <https://docs.rs/crate/calamine/latest>
- rust_xlsxwriter cannot modify an existing file: <https://docs.rs/rust_xlsxwriter/>

### Excel fidelity statement (to show users)
| Feature | Read | Preserved in export |
|---|---|---|
| Values, text, booleans, dates | yes | yes, typed |
| Number format | XLSX/XLSM only | best effort on data columns |
| Formulas | text and cached value; never evaluated | exported as values; formula text listed as metadata |
| Merged cells | regions detected; value only in top-left | no |
| Hidden rows/columns | **unverified** (X-02); rows are imported regardless | no |
| Styles | partial | no |
| Charts, pivots, macros, external links, comments | ignored, reported when detected | no |
| Password-protected | rejected | n/a |

## Repository layout
```
/
├─ Cargo.toml, rust-toolchain.toml, Cargo.lock
├─ crates/
│  ├─ acc-model/    types, ids, errors. No logic with I/O
│  ├─ acc-ingest/   file guard, readers, table builder
│  ├─ acc-engine/   schema, profile, mapping, normalize, rules, quality,
│  │                recon, validate, suggest, patch (all pure)
│  ├─ acc-store/    SQLite repositories, migrations, audit chain
│  ├─ acc-export/   plan, write, verify
│  └─ acc-app/      use cases, task orchestrator, logging
├─ src-tauri/       acc-desktop: commands, dialogs, events, capabilities
├─ frontend/src/    app/, features/<name>/, shared/, ipc/ (generated types)
├─ tests/           e2e/, golden/, fixtures/, perf/
├─ fuzz/            cargo-fuzz targets
└─ docs/            this blueprint
```
No `workers/` directory until a worker process is actually justified.
