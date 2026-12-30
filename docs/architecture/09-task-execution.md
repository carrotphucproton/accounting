# 09. Task Execution and Performance

Source: [`task-execution.mmd`](../diagrams/task-execution.mmd)

```mermaid
flowchart TB
  ipc["IPC command handlers<br/>(async, never compute)"] -->|"submit"| q["Job queue, bounded"]
  q --> sched["Scheduler<br/>1 heavy job at a time"]
  sched --> job["Job thread"]
  job -->|"parallel map, ordered collect"| pool["Rayon pool (cores - 1)"]
  job -->|"write batches, bounded channel"| writer["Single DB writer thread"]
  writer --> db[("project.db WAL")]
  reads["Read commands<br/>paged queries"] --> ro["Read-only connections"] --> db
  job -->|"progress, throttled"| ev["Event emitter"] --> ui["ui"]
  cancel["cancel(TaskId)"] -->|"CancellationToken"| job
```

| Concern | Decision |
|---|---|
| Async | Tokio only at the IPC edge; no CPU work on async workers |
| CPU | Rayon pool of max(1, cores - 1) |
| I/O | SQLite on a dedicated writer thread; read-only connections in WAL mode |
| Concurrency | one heavy job per project at a time; others queue (bounded, 8) |
| Backpressure | bounded channels (capacity 4 chunks) between parser, builder, writer |
| Priority | interactive page queries bypass the job queue; jobs are FIFO |
| Determinism | parallel map with index-ordered collect; no results depend on hash iteration order; reductions use exact types |
| Progress | stage + processed/total (unknown allowed), at most 10 events per second |
| Cancel | cooperative token checked every 4,096 rows and between stages; no cancel inside the final commit |
| Editing during a job | patches to a dataset used by a running job are refused (RES-6003) |

## Resource management
- Before import or run: estimate memory from dimensions; refuse with RES-6001 if above the budget (default min(2 GB, 40% of RAM)). Declared dimensions in a file are untrusted, so enforce a running counter as well.
- Temporary files live in `<project>/tmp/<taskId>`, removed on completion and swept at startup.
- Disk space checked before copy and export.

## Recovery
Jobs are all-or-nothing. On startup, `Running` tasks become `Failed(Interrupted)`; no resume in MVP. A parser panic is caught per job. A stack overflow or out-of-memory abort would still kill the process: the committed database survives. If fuzzing or field reports show this, move ingestion to a child process (ADR-10).

## Performance targets (hypotheses for X-04, reference PC 4 cores / 8 GB / SSD)
| Operation | Target |
|---|---|
| Import 200k x 20 xlsx | under 60 s |
| Reconcile 200k vs 200k, without fuzzy | under 20 s |
| Page query (200 rows) | under 200 ms |
| Peak memory during the above | under 1.5 GB |
| Cancel to stopped | under 2 s |
