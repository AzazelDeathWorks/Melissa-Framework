"""Three paired runs with identical hardware, question and model. No browser."""
import json
import os
import socket
from pathlib import Path
from statistics import median
import subprocess
import sys

assert {name for _,name in socket.if_nameindex()}=={"lo"}
runs=[]
for size in (4096,512,512,4096,4096,512):
    trial=json.loads(subprocess.check_output([sys.executable,"-B",Path(__file__).with_name("answer_model.py")],
        env=dict(os.environ,STUDIO_ANSWER_CONTEXT=str(size)),timeout=100))
    assert trial["verified_reopen"] and trial["warm_index"] and trial["cli_reopen"]
    for key in ("answer","line","binary_sha256","weights_sha256","server_sha256","input_tokens","output_tokens"):
        if runs:
            assert trial[key]==runs[0][key]
    assert trial["after"]["melissa"]["direct_children_sample"]==0
    if budget:=os.environ.get("STUDIO_ANSWER_PEAK_KIB"):
        assert trial["after"]["melissa"]["VmHWM"]<=int(budget)
    runs.append(trial)
summary={}
for ctx in (4096,512):
    matches=[r for r in runs if r["context"]==ctx]
    row=summary[ctx]={key:median(r[key] for r in matches) for key in ("answer_ms","ready_ms","loopback_tx_bytes")}
    for role in ("melissa","model"):
        metrics=row[role]={}
        for key in ("VmHWM","VmRSS","Threads"):
            metrics[key]=median(r["after"][role][key] for r in matches)
        for key in ("read_bytes","write_bytes","cpu_ms","rchar","wchar"):
            metrics[key]=median(r["after"][role][key]-r["before"][role][key] for r in matches)
        metrics["idle_cpu_ms_per_s"]=median(r["idle_after_1s"][role]["cpu_ms"]-r["after"][role]["cpu_ms"] for r in matches)
saved=summary[4096]["model"]["VmHWM"]-summary[512]["model"]["VmHWM"]
print(json.dumps(dict(runs=runs,median=summary,model_peak_kib_saved=saved,
                      model_peak_percent_saved=round(100*saved/summary[4096]["model"]["VmHWM"],2)),
                 ensure_ascii=False,indent=2))
