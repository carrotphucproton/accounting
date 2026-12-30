#!/usr/bin/env python3
"""Compare acc-ingest raw cells against openpyxl for every valid sample."""
import json, subprocess, sys, datetime
from pathlib import Path
import openpyxl

ROOT = Path(__file__).resolve().parent.parent

def rk(rc):
    return rc["value"]["kind"].lower()

def rv(rc):
    return rc["value"].get("value")

def main():
    files = ["date_1904.xlsx", "edge_cases.xlsx", "hoadon_A.xlsx", "soketoan_B.xlsx"]
    total_cells = 0
    mismatches = []
    for name in files:
        path = ROOT / "samples" / name
        raw = subprocess.check_output(
            ["cargo", "run", "--quiet", "--release", "-p", "acc-ingest", "--example", "dump_raw", "--", str(path)],
            cwd=ROOT,
        )
        data = json.loads(raw)
        wb = openpyxl.load_workbook(path, data_only=False)
        wbv = openpyxl.load_workbook(path, data_only=True)
        for sheet in data["sheets"]:
            ws = wb[sheet["name"]]
            wsv = wbv[sheet["name"]]
            raw_cells = {(c["row"], c["col"]): c for c in sheet["cells"]}
            for row in ws.iter_rows():
                for cell in row:
                    r, c = cell.row - 1, cell.column - 1
                    ov = cell.value
                    rc = raw_cells.get((r, c))
                    total_cells += 1
                    if ov is None:
                        if rc is not None:
                            mismatches.append((name, sheet["name"], r, c, "extra", rc))
                        continue
                    if rc is None:
                        mismatches.append((name, sheet["name"], r, c, "missing", ov))
                        continue
                    if cell.data_type == "f":
                        if rc["formula"] is None or rc["formula"].lstrip("=") != ov.lstrip("="):
                            mismatches.append((name, sheet["name"], r, c, "formula", ov, rc["formula"]))
                        cached = wsv[cell.coordinate].value
                        if cached is not None:
                            k = rk(rc)
                            if isinstance(cached, bool):
                                if k != "bool" or rv(rc) != cached:
                                    mismatches.append((name, sheet["name"], r, c, "cached", cached, rc["value"]))
                            elif isinstance(cached, (int, float)):
                                if k != "number" or float(rv(rc)) != float(cached):
                                    mismatches.append((name, sheet["name"], r, c, "cached", cached, rc["value"]))
                            elif isinstance(cached, str):
                                if k != "text" or rv(rc) != cached:
                                    mismatches.append((name, sheet["name"], r, c, "cached_str", cached, rc["value"]))
                        else:
                            if rc["cached"] != "Some(Absent)":
                                mismatches.append((name, sheet["name"], r, c, "cache_absent", rc["cached"]))
                    elif isinstance(ov, (datetime.datetime, datetime.date)):
                        if rk(rc) != "date_serial":
                            mismatches.append((name, sheet["name"], r, c, "date", str(ov), rc["value"]))
                        else:
                            expected = wb.epoch + datetime.timedelta(days=float(rv(rc)))
                            if expected.date() != (ov.date() if isinstance(ov, datetime.datetime) else ov):
                                mismatches.append((name, sheet["name"], r, c, "date", str(ov), rc["value"]))
                    elif isinstance(ov, bool):
                        if rk(rc) != "bool" or rv(rc) != ov:
                            mismatches.append((name, sheet["name"], r, c, "bool", ov, rc["value"]))
                    elif isinstance(ov, (int, float)):
                        if rk(rc) not in ("number", "int") or float(rv(rc)) != float(ov):
                            mismatches.append((name, sheet["name"], r, c, "number", ov, rc["value"]))
                    elif isinstance(ov, str):
                        if rk(rc) != "text" or rv(rc) != ov:
                            mismatches.append((name, sheet["name"], r, c, "text", ov, rc["value"]))
        # date system
        if bool(wb.epoch.year == 1904) != data["date_1904"]:
            mismatches.append((name, "date_1904", data["date_1904"], wb.epoch.year))
    print(json.dumps({"files": files, "cells_checked": total_cells, "mismatches": mismatches[:20], "mismatch_count": len(mismatches)}, ensure_ascii=False, indent=1))
    return 1 if mismatches else 0

if __name__ == "__main__":
    sys.exit(main())
