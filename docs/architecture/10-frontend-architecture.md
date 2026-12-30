# 10. Frontend Architecture

## Pages
| Route | Components |
|---|---|
| /projects | ProjectList, CreateProject, BackupRestore |
| /p/:id/files | ImportWizard (FilePicker, ParseReport, HeaderPicker, ColumnTypeGrid), WorkbookPreview |
| /p/:id/quality | ProfileDashboard, FindingTable, SuggestionPanel |
| /p/:id/recon/new | SideSelector, ColumnMapper, PassEditor, ToleranceEditor, ConfigCheck |
| /p/:id/recon/:run | OutcomeTabs, ResultTable, ProofDrawer, StaleBanner |
| /p/:id/review | ReviewQueue, SideBySideCompare, DecisionBar |
| /p/:id/history | AuditTimeline, UndoRedo |
| /p/:id/export | ExportOptions, LimitationAcknowledge |
| global | AppShell, TaskTray, ErrorDialog |

## State
- Server state: TanStack Query, keyed by (dataset, revision) or (run, decisionSeq), so stale pages cannot be reused.
- UI state: Zustand (selection, filters, wizard step).
- No global copy of datasets.

## Backend communication
Typed wrappers in `src/ipc`, types generated from Rust (ts-rs or specta; choose in X-06). Events only signal "something changed" or progress; data is fetched by query.
```ts
export interface PageReq { cursor?: string; limit: number; filter?: Filter; sort?: Sort }
export interface Page<T> { items: T[]; nextCursor?: string; total: number }
export interface TaskEvent { taskId: string; state: TaskState; stage: string; done: number; total?: number }
export interface IpcError { code: string; category: string; messageKey: string;
  params: Record<string, string>; action?: string; correlationId: string }
```
Money and large integers cross IPC as **strings**; the UI only formats them.

## States
Every data view implements: loading (skeleton), empty (says why: no import, filtered out, not yet run), error (code, plain Vietnamese message, next action), incomplete (banner), stale (banner).

## Large tables
Server-side paging, sort and filter; row virtualization; column virtualization above 30 columns; 200 rows per page. "Select all" means "all matching this filter", executed in the backend with a count confirmation.

## Review safety
No default-focused confirm button on Ambiguous or Potential. No bulk confirm for Potential, Ambiguous or typo suggestions. Differences are marked by text and icon, not colour only.
