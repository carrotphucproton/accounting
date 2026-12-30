# 04. Data Architecture

Source: [`data-model.mmd`](../diagrams/data-model.mmd)

```mermaid
erDiagram
  PROJECT ||--o{ SOURCE_FILE : registers
  SOURCE_FILE ||--o{ WORKSHEET : contains
  WORKSHEET ||--o{ DATASET : yields
  DATASET ||--o{ DATA_COLUMN : has
  DATA_COLUMN ||--o{ COLUMN_CHUNK : stores
  DATASET ||--o{ ROW_RECORD : indexes
  DATASET ||--o{ PATCH_SET : versioned_by
  PATCH_SET ||--|{ PATCH_OP : contains
  DATASET ||--o{ QUALITY_RUN : inspected_by
  QUALITY_RUN ||--o{ FINDING : produces
  FINDING ||--o{ SUGGESTION : may_propose
  SUGGESTION ||--o| PATCH_SET : accepted_as
  PROJECT ||--o{ RECON_RUN : executes
  RECON_RUN ||--|{ RECON_INPUT : pins
  DATASET ||--o{ RECON_INPUT : used_in
  RECON_RUN ||--o{ MATCH_GROUP : decides
  MATCH_GROUP ||--|{ MATCH_MEMBER : has
  ROW_RECORD ||--o{ MATCH_MEMBER : participates
  RECON_RUN ||--o{ CANDIDATE : suggests
  MATCH_GROUP ||--o{ REVIEW_DECISION : reviewed_by
  PROJECT ||--o{ RUN_GROUP : has
  RUN_GROUP ||--|{ RECON_RUN : collects
  PROJECT ||--o{ REJECTION : remembers
  PROJECT ||--o{ RULESET : stores
  PROJECT ||--o{ AUDIT_EVENT : records
  PROJECT ||--o{ TASK : runs
```

## Levels
`Project > SourceFile > Worksheet > Dataset (a confirmed table region) > Column / Row > Cell`

A **Dataset** is what engines work on. A worksheet may yield several. Workbook = SourceFile after parsing.

## Core types
```rust
pub struct Sha256(pub [u8; 32]);
pub struct DatasetId(pub Uuid);  // same newtype pattern for FileId, SheetId, ColumnId, RunId
pub struct RowId(pub u32);       // ordinal inside a dataset, stable for its lifetime
pub struct Revision(pub u32);    // 0 = as imported

pub enum RawValue {              // what the file says
    Empty,
    Text(Box<str>),              // "" is Text, not Empty
    Number(f64),                 // Excel's native numeric storage
    Bool(bool),
    DateSerial(f64),             // numeric cell with a date number format
    IsoDateTime(Box<str>),
    Error(ExcelError),
    Unknown(Box<str>),
}

pub struct Cell {                // materialised view; not stored one object per cell
    pub value: RawValue,
    pub formula: Option<Formula>,
    pub number_format: Option<FormatId>,
    pub source: SourceRef,
}
pub struct Formula { pub text: Box<str>, pub cached: CachedState }
pub enum CachedState { Present, Absent }   // cached value, if present, is Cell.value

pub struct SourceRef { pub file: FileId, pub file_hash: Sha256, pub sheet: SheetId,
                       pub row: u32, pub col: u16 }   // A1 address is derived

pub enum LogicalType { Text, Code, Integer, Decimal, Money, Date, DateTime, Bool }

pub enum Normalized {
    Missing,
    Text(Box<str>), Code(Box<str>), Integer(i64),
    Decimal(rust_decimal::Decimal),
    Money { amount: Decimal, currency: Option<CurrencyCode> },
    Date(NaiveDate), DateTime(NaiveDateTime), Bool(bool),
    Invalid(InvalidReason),
}
pub struct Trace { pub profile: ProfileId, pub profile_version: u32, pub steps: SmallVec<[StepId; 4]> }

pub struct Column { pub id: ColumnId, pub source_col: u16, pub header: Box<str>,
                    pub logical: LogicalType, pub norm: NormSpec }
pub struct Dataset { pub id: DatasetId, pub sheet: SheetId, pub region: Region,
                     pub columns: Vec<Column>, pub source_rows: Vec<u32>,  // RowId -> sheet row
                     pub cells: Vec<ColumnData>, pub base_hash: Sha256 }
pub enum RowClass { Data, Header, Title, Blank, TotalRow }  // every row in the used range has one
```

Review, finding, match and patch entities are defined in files 06 to 08. Project and Task:
```rust
pub struct Project { pub id: ProjectId, pub name: String, pub schema_version: u32 }
pub struct Task { pub id: TaskId, pub kind: TaskKind, pub state: TaskState,
                  pub progress: Progress, pub error: Option<AppError> }
pub enum TaskState { Queued, Running, Cancelling, Succeeded, Failed, Cancelled }
```

## Rules for hard cases
| Case | Rule |
|---|---|
| Leading zeros, text cell | kept byte for byte in raw |
| Leading zeros, numeric cell with format like `000000` | XLSX: reconstruct display text for `Code` columns using the format, record the step. Other formats without that information: raise finding `Q-ZERO-LOST-RISK`; never pad by guess. The value is flagged `CodeUncertain` and can never auto-confirm |
| Code columns | stored and matched as text. Stripping zeros is an explicit per-pass option, off by default |
| Excel serial, 1900 system | serial 60 is Excel's non-existent 29/02/1900: Invalid. Serials below 60 and above 60 use different epochs |
| 1904 system | read the workbook flag; never assume |
| Text dates | parsed only with the column's declared pattern (e.g. dd/MM/yyyy). If the sample fits both dd/MM and MM/dd, the user must choose |
| Decimal precision | numbers arrive as f64. Round to 15 significant digits (Excel's own precision), then convert to Decimal and record the step, so a cached 0.30000000000000004 reads as 0.3. Integers of 16 digits or more, and identifiers stored as numbers beyond 15 digits, get finding `Q-PRECISION` and flag `Precision` |
| Arithmetic | Decimal only, checked operations; no f64 sums |
| Currency | amount and currency separate; no FX conversion; different currencies are a Conflict |
| Locale numbers | column declares decimal and grouping separators. `1.234` is ambiguous without it: Invalid until declared |
| Empty vs "" | Raw keeps the difference; normalization maps both to Missing and records which |
| Formula | never evaluated; cached value used and flagged; absent cache gives Invalid(NoCachedValue) |
| Formula error | `Error` value, Invalid for any typed column |
| Unicode | NFC for comparison; raw untouched. Vietnamese tone placement variants (hoà / hòa) survive NFC: optional fold step. NFKC is not used |
| Legacy TCVN3/VNI font text | detect heuristically and warn; no conversion in MVP |
| Merged cells | value only at top-left; fill-down is a user-approved step, never automatic |

## Where data lives
| Store | Contents |
|---|---|
| Memory | open datasets as typed columns, string interner per dataset, join indexes during a run |
| Columnar (same structures) | `ColumnData`: typed vector + validity bitmap + sparse side map for formulas/errors/formats |
| SQLite | source registry, column chunks (4096 rows, compressed), patches, runs, findings, decisions |
| Audit table | events with before/after values of changed cells only |

Normalized values are derived: cached in memory, not persisted, except key and compare snapshots of matched or reviewed rows, so decisions stay explainable.

Memory estimate to verify (X-04): 4 million cells at 24 to 48 bytes is about 100 to 200 MB per dataset, excluding strings.

## Tạm thời — chốt ở P2/P3
Các shape dưới đây được đặt tối thiểu trong `acc-model` (P1.2) vì tài liệu chưa định nghĩa đầy đủ. Chúng **chưa phải hợp đồng cuối** và sẽ được chốt khi làm P2/P3 (thay đổi public shape cần approval theo R-23).
| Type | Shape tạm |
|---|---|
| `Region` | `start_row, start_col, end_row, end_col`; constructor từ chối end < start |
| `NormSpec` | `profile: ProfileId, profile_version: u32, date_pattern: Option<Box<str>>, decimal_separator: Option<char>, grouping_separator: Option<char>, strip_leading_zeros: bool, currency: Option<CurrencyCode>` |
| `ProfileId`, `StepId` | newtype bọc `Box<str>` |
| `Trace` | `profile, profile_version, steps: Vec<StepId>` |
| `InvalidReason` | `MissingValue, NotParseable, OutOfRange, AmbiguousDate, AmbiguousSeparator, Series60, NoCachedValue, FormulaError, PrecisionLost` |
| `ExcelError` | `Null, Div0, Value, Ref, Name, Num, NotAvailable, Other(Box<str>)` |
| `ColumnValues` | một nhánh typed `Vec<Option<T>>` cho `Text, Code, Integer, Decimal, Money, Date, DateTime, Bool` |
| `ColumnData` | `values: ColumnValues` + `sparse: BTreeMap<u32, CellMetadata>` với `CellMetadata { raw, formula, number_format }` |
| `TaskKind` | `ImportParse, ImportBuild, QualityRun, ReconRun, Export` |
| `Progress` | `stage, processed, total: Option<u64>`; từ chối `processed > total` |
| `Category`, `Severity`, `SafeValue`, `Location`, `UserAction` | enum/struct nhỏ cho `AppError`; `ErrorCode` validate prefix + chữ số theo architecture/14 |
| `PassId`, `ColumnPair`, `Origin`, `SumCheck`, `FieldDiff`, `Signal`, `Conflict` | shape tối thiểu dùng trong `Proof`, `MatchGroup`, `Candidate` (architecture/06); sẽ chốt ở P3 |
| `MatchGroup`, `Decision` | field private, chỉ tạo/đọc qua constructor + getter; serde `try_from` qua constructor để từ chối trạng thái không hợp lệ |

