# 01. System Context

Source: [`system-context.mmd`](../diagrams/system-context.mmd)

```mermaid
flowchart LR
  acct["Accountant"]
  subgraph machine["User's computer (offline boundary)"]
    app["Accounting Data Intelligence (desktop app)"]
    src[("Source workbooks<br/>read-only")]
    proj[("Project folder<br/>SQLite + source copies")]
    out[("Exported .xlsx<br/>always new files")]
    excel["Excel or other spreadsheet app"]
  end
  acct -->|"configure, review, approve"| app
  src -->|"read bytes once"| app
  app <-->|"datasets, decisions, audit"| proj
  app -->|"write and verify"| out
  out -->|"open"| excel
  acct --> excel
```

## Actors and external things
| Item | Role | Trust |
|---|---|---|
| Accountant | configures, reviews, approves | trusted to decide, can make mistakes |
| Source workbooks | input | **untrusted** (may be malformed or malicious) |
| Project folder | persistent state | trusted only after integrity checks |
| Exported workbook | output | verified before it is exposed |
| Excel | opens exports | outside the system; its re-saving is not controlled |

## Architecture principles
| ID | Principle | Enforced by |
|---|---|---|
| P1 | Deterministic core | `acc-engine` has no I/O, clock, randomness or network |
| P2 | Fail closed | ambiguous or unparsable never becomes a result |
| P3 | Immutable source | read-only open, hashed private copy, patches as overlay |
| P4 | Traceability | every value resolves to file hash, sheet, cell |
| P5 | Conservation | invariants checked before a run is saved |
| P6 | Human in the loop | origin recorded: System, AiSuggestion, UserApproved, UserEdited |
| P7 | Offline and private | no network permission, no telemetry |

## Offline model
No component opens a socket. The installer carries the WebView2 runtime. Updates are manual installers. Time comes from the local clock and is recorded as information only, never used for ordering (sequence numbers are).

## Trust boundaries
1. File bytes to parser.
2. WebView to Rust (all IPC input is validated; UI never supplies file paths).
3. Stored data to engine (schema version and hashes checked on open).
4. Data to exported spreadsheet (formula injection).
