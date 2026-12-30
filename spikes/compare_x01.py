import json, sys, subprocess
from pathlib import Path
import openpyxl

DUMP = Path("spikes/evidence/dumps")
SAMPLES = Path("samples")

def col_letter(c):
    s=""
    c+=1
    while c:
        c,r=divmod(c-1,26); s=chr(65+r)+s
    return s

def cmp_xlsx(path):
    name=path.name
    d=json.loads((DUMP/(name+".json")).read_text())
    wb=openpyxl.load_workbook(path, data_only=False)
    wbv=openpyxl.load_workbook(path, data_only=True)
    res={"file":name,"value_mismatches":[],"formula_mismatches":[],"format_mismatches":[],"date_mismatches":[],"sheet_mismatches":[]}
    cal_sheets={s["name"]:s for s in d["sheets"]}
    if set(cal_sheets)!=set(wb.sheetnames):
        res["sheet_mismatches"].append({"openpyxl":wb.sheetnames,"calamine":list(cal_sheets)})
    for ws in wb.worksheets:
        cs=cal_sheets.get(ws.title)
        if not cs: continue
        ovis="Hidden" if ws.sheet_state=="hidden" else ("VeryHidden" if ws.sheet_state=="veryHidden" else "Visible")
        if ovis!=cs["visible"]:
            res["sheet_mismatches"].append({"sheet":ws.title,"openpyxl":ovis,"calamine":cs["visible"]})
        # compare every cell in openpyxl used range
        for row in ws.iter_rows():
            for cell in row:
                key=f"{ws.title}!{cell.row-1}:{cell.column-1}"
                cv=d["cells"].get(key,{"kind":"Empty"})
                ov=cell.value
                vv=wbv[ws.title][cell.coordinate].value
                # value comparison
                if ov is None:
                    if cv["kind"] not in ("Empty",): res["value_mismatches"].append({"cell":key,"openpyxl":None,"calamine":cv})
                elif isinstance(ov,bool):
                    if cv.get("value")!=ov: res["value_mismatches"].append({"cell":key,"openpyxl":ov,"calamine":cv})
                elif isinstance(ov,(int,float)):
                    cval=cv.get("value") if cv["kind"] in ("Int","Float","DateTime") else None
                    if cv["kind"]=="DateTime": cval=cv["serial"]
                    if cval is None or float(cval)!=float(ov):
                        res["value_mismatches"].append({"cell":key,"openpyxl":ov,"calamine":cv})
                elif isinstance(ov,str):
                    if cell.data_type == "f":
                        if cv.get("kind")=="String" or cv["kind"]!="Empty":
                            # formula cell: calamine value is cached; compare cached via wbv
                            pass
                        # check formula text
                        cf=d["formulas"].get(key)
                        if cf is None or cf.lstrip("=")!=ov.lstrip("="):
                            res["formula_mismatches"].append({"cell":key,"openpyxl":ov,"calamine":cf})
                        if vv is not None:
                            if cv.get("value")!=vv:
                                res["value_mismatches"].append({"cell":key,"openpyxl_cached":vv,"calamine":cv})
                        else:
                            if cv["kind"]!="Empty":
                                res["value_mismatches"].append({"cell":key,"openpyxl_cached":None,"calamine":cv})
                    else:
                        if cv.get("kind")!="String" or cv.get("value")!=ov:
                            res["value_mismatches"].append({"cell":key,"openpyxl":ov,"calamine":cv})
                elif isinstance(ov,(__import__('datetime').datetime,__import__('datetime').date,__import__('datetime').time)):
                    if cv["kind"]!="DateTime":
                        res["date_mismatches"].append({"cell":key,"openpyxl":str(ov),"calamine":cv})
                    else:
                        y,mo,da,h,mi,s,ms=cv["ymdhm"]
                        if (ov.year,ov.month,ov.day,ov.hour,ov.minute,ov.second)!=(y,mo,da,h,mi,s):
                            res["date_mismatches"].append({"cell":key,"openpyxl":str(ov),"calamine":cv})
                else:
                    res["value_mismatches"].append({"cell":key,"openpyxl":repr(ov),"calamine":cv})
                # number format
                nf=cell.number_format
                cst=d["styles"].get(ws.title,{}).get(f"{cell.row-1}:{cell.column-1}")
                cnf=cst["code"] if cst else "General"
                if nf and nf!="General" and cnf!=nf:
                    res["format_mismatches"].append({"cell":key,"openpyxl":nf,"calamine":cnf})
    # merges
    for ws in wb.worksheets:
        om=[f"{m.min_col}{m.min_row}:{m.max_col}{m.max_row}" for m in ws.merged_cells.ranges]
        cm=[f"{c1+1}{r1+1}:{c2+1}{r2+1}" for r1,c1,r2,c2 in d["merges"].get(ws.title,[])]
        if sorted(om)!=sorted(cm):
            res["sheet_mismatches"].append({"sheet":ws.title,"merges_openpyxl":sorted(om),"merges_calamine":sorted(cm)})
    return res

results=[]
for p in list(sorted(SAMPLES.glob("*.xlsx"))) + sorted(Path("spikes/fixtures").glob("*.xlsx")):
    if p.name.startswith("broken") or p.name=="large_200k.xlsx": continue
    results.append(cmp_xlsx(p))
for r in results:
    print(r["file"], {k:len(v) for k,v in r.items() if isinstance(v,list)}, )
    for k,v in r.items():
        if isinstance(v,list) and v: print("  ",k,v[:5])
Path("spikes/evidence/x01_openpyxl_compare.json").write_text(json.dumps(results,indent=1,ensure_ascii=False))
