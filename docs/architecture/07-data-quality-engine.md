# 07. Data Quality and Rule Engine

## Four classes, never mixed
| Class | Meaning | Severity allowed |
|---|---|---|
| HardValidation | deterministically wrong under declared config | Error, Warning |
| SoftValidation | probably wrong | Warning, Info |
| Anomaly | statistically unusual, may be correct | Info, Warning |
| Correction | a proposed value | n/a (it is a Suggestion) |

## Interface
```rust
pub trait Rule: Send + Sync {
    fn meta(&self) -> &RuleMeta;
    fn validate_config(&self, cfg: &RuleConfig, schema: &TableSpec) -> Result<(), RuleError>;
    fn evaluate(&self, ctx: &RuleContext, cfg: &RuleConfig, out: &mut dyn FindingSink)
        -> Result<(), RuleError>;
}
pub struct RuleMeta { pub id: &'static str, pub version: u32, pub class: RuleClass,
    pub default_severity: Severity, pub depends_on: &'static [&'static str], pub priority: u16 }
pub struct Finding { pub rule: RuleId, pub rule_version: u32, pub severity: Severity,
    pub class: RuleClass, pub cells: Vec<CellRef>, pub message_key: String,
    pub params: BTreeMap<String, String>, pub fingerprint: Sha256 }
```
- **Order:** topological by `depends_on`, ties by `priority` then id. Cycles rejected at registration.
- **Severity:** default from metadata; the user may raise or lower; the change is stored in the rule set.
- **Versioning:** any change of behaviour bumps `version`. A rule set is an immutable JSON document with its own hash.
- **Errors:** a rule that errors marks itself `Errored`; dependants are `Skipped`; the report is `Incomplete` and the UI must not show "no problems".
- **Conflicting rules:** two suggestions giving different values for one cell are both shown as a conflict; neither can be bulk-accepted.

## Built-in rules (first set)
| ID | Class | Check |
|---|---|---|
| Q-REQUIRED | Hard | required column is Missing |
| Q-TYPE | Hard | value cannot be normalized to the column type |
| Q-DATE | Hard | invalid or impossible date |
| Q-DUP-KEY | Hard | declared key not unique |
| Q-TAXID-SHAPE | Soft | declared tax-id column is not 10 digits or 10 digits-3 digits (shape only; confirm formats with a domain expert) |
| Q-DUP-ROW | Soft | identical rows |
| Q-SPACE | Soft | leading, trailing, repeated or non-breaking spaces |
| Q-CODE-ZERO | Soft | codes differing only by leading zeros |
| Q-ZERO-LOST-RISK | Soft | numeric cell in a Code column without format evidence |
| Q-NAME-VARIANT | Soft | same code with different names |
| Q-FORMULA-NOCACHE | Hard | formula without cached value |
| Q-PRECISION | Soft | more than 15 significant digits |
| Q-TOTAL-MISMATCH | Soft | confirmed total row differs from sum of data rows |
| Q-OUTLIER-MAD | Anomaly | robust z-score on amounts, median/MAD, minimum 30 values; reports method and threshold |
| Q-SCHEMA-DIFF | Soft | compared tables lack mapped columns or differ in type |

## Corrections
Offered only for unambiguous transformations (trim, NFC, declared date pattern to a real date) or for likely typos with evidence (e.g. a code at edit distance 1 from a far more frequent one). Typo suggestions are never bulk-acceptable.

## User-defined rules
Declarative JSON over a closed set of operators: `required, unique, equals, compare, in_set, length, regex, date_between, sum_equals`. No scripts, no SQL, no dynamic loading. Regex uses Rust's `regex` crate (linear time) with a size limit. Unknown fields are rejected.
```json
{"id":"U-001","version":1,"severity":"error",
 "when":{"column":"status","op":"equals","value":"POSTED"},
 "assert":{"column":"voucherNo","op":"required"}}
```
