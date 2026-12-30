# 06. Reconciliation Engine

## Inputs
Two sides per run: A (reference) and B. Several comparison files are several runs in one **run group**, followed by a cross-run check (below).

```json
{
  "sideA": {"datasetId": "...", "revision": 2},
  "sideB": {"datasetId": "...", "revision": 0},
  "required": ["invoiceNo", "amount"],
  "passes": [
    {"id":"p1","kind":"exact","identity":true,
     "keys":[{"a":"sellerTaxId","b":"mst"},{"a":"series","b":"kyHieu"},{"a":"invoiceNo","b":"soHD"}],
     "profile":"strict"},
    {"id":"p2","kind":"composite","identity":true,"keys":["...same..."],"profile":"trim_case_nfc","autoConfirm":true}
  ],
  "compare": [{"a":"amount","b":"thanhTien","tolerance":"0"},
              {"a":"date","b":"ngay","toleranceDays":0}],
  "group": null,
  "fuzzy": {"enabled":true,"topK":5,"block":["amount"],"minScore":0.80}
}
```

## Strategy selection
The user chooses keys. The system proposes mappings and reports, per proposed key, uniqueness and missing rate on each side. It never switches strategy by itself.

| MatchKind | Meaning |
|---|---|
| Exact | strict profile (NFC only), one key column |
| Composite | strict profile, several key columns |
| Normalized | equal only after declared transformations (listed in proof) |
| Group | 1:N satisfying a group rule |
| Manual | decided by a user |

## Outcomes (exactly one per record)
`Matched, GroupMatched, PendingReview, Conflict, Ambiguous, Potential, Unmatched, Invalid, Excluded`
- **Matched / GroupMatched:** only AutoConfirmed or UserConfirmed pairs.
- **PendingReview:** pairing proposed by keys, no differences, but not allowed to auto-confirm. Never counted or exported as matched.
- **Conflict:** pairing established by key, but a compare field differs or is Missing on either side.
- **Potential:** no pairing, at least one fuzzy candidate.
- **Invalid:** a `required` field is Missing or Invalid.
- **Excluded:** total row or user exclusion, with reason.

## Safety guards (independent of configuration)
- **Guard key:** NFC, trim, collapse spaces, case fold, Vietnamese tone-placement fold, strip punctuation and leading zeros. It is used **only to detect collisions**, over all non-excluded rows including Invalid ones, never to create a match.
- **Auto-confirm needs all of:** an `identity` pass with `autoConfirm`; exactly one row per side under both the pass key and the guard key; no other identity pass whose keys are complete on both rows but differ, or which links either row elsewhere; all compare values present and equal within tolerance; no `CodeUncertain` or `Precision` flag on a key or compare value; no prior user rejection.
- A guard collision gives **Ambiguous** for the whole colliding set. This produces more review work on purpose.
- Non-identity passes (for example amount + date) can only give PendingReview.

## Proof, not score
```rust
pub struct MatchGroup { pub id: GroupId, pub kind: MatchKind, pub state: ReviewState,
    pub a: Vec<RowId>, pub b: Vec<RowId>, pub proof: Proof, pub diffs: Vec<FieldDiff> }
pub struct Proof { pub pass: PassId, pub key: Vec<(ColumnPair, String)>, pub steps: Vec<StepId>,
    pub uniqueness: (u32, u32), pub aggregate: Option<SumCheck>, pub origin: Origin }
pub enum ReviewState { AutoConfirmed, NeedsReview, UserConfirmed, UserRejected }
pub struct Candidate { pub a: RowId, pub b: RowId, pub score: f32, pub signals: Vec<Signal> }
pub struct Conflict { pub group: GroupId, pub diffs: Vec<FieldDiff> }
pub struct Decision { pub action: DecisionAction, pub rows_a: Vec<RowId>, pub rows_b: Vec<RowId>,
    pub expected_row_hashes: Vec<Sha256>, pub reason: Option<String> }
```
`Candidate` has no path to `MatchGroup` except through a user `Decision`. This is a type-level rule.

## Algorithm
```text
classify every record: Excluded | Invalid | Open ; set flags CodeUncertain, Precision
G = guard-key indexes over all non-excluded rows of A and B

# 1. group stage (only if configured), before any pairwise pass
for g in sorted(guard groups of the group key):
    if one side has exactly 1 row and the other has >= 2 rows (ALL rows with that guard key):
        if any member is Invalid: members that are Open become Ambiguous; lock
        else if checked_sum(many) within tolerance of one, and shared fields present and agree:
            auto = group.autoConfirm and strict keys identical and no flags and no rejection
            outcome = GroupMatched if auto else PendingReview
        else: Conflict(AggregateMismatch)
        lock

# 2. pairwise passes, most specific first
for pass in passes:
    keyA, keyB = index Open rows by typed tuple canonical_key(pass)   # Missing component => no key
    for k in sorted(keyA and keyB both contain k):
        as, bs = keyA[k], keyB[k]
        if |as|==1 and |bs|==1 and guard group of (as, bs) is exactly (as, bs):
            pair; diffs = compare(as, bs)
            outcome = Conflict if diffs else (Matched if auto_confirm_allowed else PendingReview)
        else:
            outcome = Ambiguous for every Open row in the colliding set
        lock                                   # looser passes cannot rescue

# 3. contradiction check over identity passes; demote the connected component to Ambiguous
# 4. candidates for remaining Open rows: union of top-K per A row and top-K per B row, ties kept
#    Potential if any, else Unmatched; rows in skipped blocks get flag NotSearched
validate_run(); persist
```
`autoConfirm` defaults to true only for strict identity passes.

## Multi-file run group
After all runs: if one A record is paired (Matched, GroupMatched or PendingReview) in two or more runs, every such pair becomes PendingReview with flag `DoubleClaim` (possible double payment or split). Confirming more than one needs an explicit acknowledgement. The combined summary counts each A record once.

## Matching modes
- **One-to-one:** unique on both sides, as above. No greedy "best of several"; no assignment optimisation.
- **One-to-many:** all rows sharing the group key form the group. No automatic subset-sum: several subsets can give the same total, which is not proof. A bounded subset search (at most 20 members) may be offered later as Potential only.
- **Many-to-many:** always Ambiguous.
- **Duplicates:** reported per side; identical duplicate rows stay Ambiguous because which one corresponds is unknown.

## Fuzzy
Blocking (same amount, date window or key prefix), then Jaro-Winkler or Damerau-Levenshtein on text keys. Blocks above 5,000 x 5,000 are skipped, recorded in run diagnostics, and their rows flagged `NotSearched` so they are not read as "nothing similar exists". Scores order the review list only.

## Human review
| Action | From | To |
|---|---|---|
| confirm | PendingReview | Matched / GroupMatched |
| confirm candidate | Potential | Matched, or Conflict (UserConfirmed) if diffs |
| confirm chosen rows | Ambiguous | chosen: as above. **Leftover rows stay Ambiguous**, even if only one remains |
| confirm | Conflict | stays Conflict, UserConfirmed, so differences never vanish |
| reject / unmatch | any paired state | Unmatched with reason `UserRejected`; pair remembered |
| note | any | unchanged |

Each decision carries expected row hashes, is applied by `apply_decision` with both views, saved atomically with its audit event, and revalidated. Decisions on a Stale run are refused (REC-5005).

**Across runs:** rejections are passed into `reconcile` and block auto-confirmation of that pair. They are keyed by source reference plus a hash of the key and compare values only, so editing an unrelated cell does not lose them; indistinguishable duplicates are all blocked. Earlier confirmations are re-applied only after the user previews them, and only where that key is still unique.

## Invariants (checked by `validate_run`, also property tests)
`validate_run` recomputes guard uniqueness, group completeness and contradictions with its own simple implementation.
| ID | Invariant |
|---|---|
| I1 | every RowId of both inputs has exactly one outcome in a run |
| I2 | sum of outcome counts equals row count, per side |
| I3 | per side and amount column, the sum over outcomes equals the input sum of parseable values; unparseable count reported |
| I4 | a row belongs to at most one MatchGroup per run |
| I5 | each auto-confirmed pair satisfies every condition under "Safety guards" |
| I6 | no AutoConfirmed group has diffs or blocking flags |
| I7 | a group contains all rows sharing its guard key and satisfies the sum rule |
| I8 | Ambiguous and Potential are never AutoConfirmed |
| I9 | permuting input rows gives the same result when compared by source reference and content |
| I10 | swapping A and B mirrors the result, for configs without a group rule |
| I11 | in a run group, no A record is auto-confirmed in two runs |

## Large data
Hash joins are O(n+m) expected. Partition keys by hash and process partitions in parallel, then sort output by key: deterministic regardless of thread count. Candidate generation is the only potentially quadratic step, so it is bounded by blocking. No spilling to disk in MVP: over the memory budget the run is refused with RES-6001

Các type chưa được mô tả đầy đủ (`PassId`, `ColumnPair`, `Origin`, `SumCheck`, `FieldDiff`, `Signal`, `Conflict`) có shape tạm liệt kê ở mục "Tạm thời — chốt ở P2/P3" của `04-data-architecture.md`; chốt ở P3.
