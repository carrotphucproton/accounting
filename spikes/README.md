# Phase 0 spikes

Experimental code only (discarded after Phase 0). No product code.

## Layout
- `p0/` – Rust workspace crate with spike binaries (`calamine 0.41`, `rust_decimal`, `rust_xlsxwriter`, `ts-rs`, `quick-xml`, `zip`).
- `fixtures/` – generated edge fixtures (`x01_extra.xlsx`, `large_1m.xlsx` 86 MB, `hostile/*.xlsx`).
- `evidence/` – machine-readable dumps, comparison JSON and benchmark outputs.
- `compare_x01.py` – openpyxl oracle comparison (needs `openpyxl` in a Python env).
- `gen_hostile.py` – generator script for hostile fixtures (run with Python and openpyxl).

## Reproduce
```bash
# from repo root, with cargo and python (openpyxl) available
cd spikes/p0
cargo build --release --bins
# X-01/X-02 dumps and openpyxl compare
for f in ../../samples/*.xlsx ../../samples/*.xls; do ./target/release/dump "$f" > "../../spikes/evidence/dumps/$(basename "$f").json"; done
./target/release/dump ../../spikes/fixtures/x01_extra.xlsx > ../../spikes/evidence/dumps/x01_extra.xlsx.json
# python env with openpyxl open: use it below
python ../../spikes/compare_x01.py
# X-02
./target/release/x02_meta ../../samples/edge_cases.xlsx
# X-03: compare dumps/hoadon_A.xls.json with dumps/hoadon_A.xlsx.json
# X-04
./target/release/gen_1m ../../spikes/fixtures/large_1m.xlsx 1000000
/usr/bin/time -v ./target/release/x04_bench ../../samples/large_200k.xlsx
/usr/bin/time -v ./target/release/x04_bench ../../spikes/fixtures/large_1m.xlsx
# X-05
./target/release/x05_decimal ../../spikes/evidence/dumps/*.json
# X-06
./target/release/x06_ipc
# X-07
for f in ../../samples/broken_*.xlsx ../../spikes/fixtures/hostile/*.xlsx; do ./target/release/x07_guard "$f"; done
```
