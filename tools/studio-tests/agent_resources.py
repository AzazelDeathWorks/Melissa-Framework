"""Linux agent service process only. Requires no third party modules."""
from local_model import launch, stats, sha
from pathlib import Path
import http.client
import json
import os
import re
import tempfile
import time

binary = Path(os.environ["MELISSA_BIN"]).resolve(strict=True)
digest = sha(binary)

def run(root):
    workspace = root/"project"
    workspace.mkdir()
    data = b"example text 01\n"*65536
    assert len(data) == 1048576
    for i in range(24):
        (workspace/f"note-{i}.txt").write_bytes(data+(b"\nReleaseMarker\n" if i==17 else b""))
    with launch([binary,"--home",root/"state","gui","--no-open","--workspace",workspace],root,True) as app:
        link = re.search(r"127\.0\.0\.1:(\d+)/#token=([a-f0-9]+)",app.stdout.readline())
        assert link
        def post(operation=None):
            payload = {"action":"list"} if not operation else dict(
                action="change",project=view["project"],revision=view["revision"],operation=operation)
            conn = http.client.HTTPConnection("127.0.0.1",int(link[1]),timeout=60)
            try:
                conn.request("POST","/api/agents",json.dumps(payload),{
                    "Content-Type":"application/json","X-Melissa-Token":link[2]})
                resp = conn.getresponse()
                data = json.loads(resp.read())
                assert resp.status==200,data.get("error")
                return data["data"]
            finally:
                conn.close()
        view=post()
        initial=stats(app)
        for i in range(24):
            view=post(dict(kind="create",name=f"Ajan {i+1}",runs=10,search=True,output_tokens=0))
        assert len(view["agents"])==24
        before=stats(app)
        time.sleep(2)
        idle=stats(app)
        start=time.monotonic()
        view=post(dict(kind="run",agent=view["agents"][0]["id"],query="releasemarker",delay_seconds=0))
        elapsed=round((time.monotonic()-start)*1000)
        after=stats(app)
        assert len(view["jobs"])==1
        result=view["jobs"][0]["result"]
        assert result["model_calls"]==0 and result["hits"][0]["path"]=="note-17.txt"
        assert result["hits"][0]["excerpt"]=="ReleaseMarker"
        stored=sum(p.stat().st_size for p in (root/"state"/"projects").rglob("book.enc"))
        print(json.dumps(dict(binary_sha256=digest,empty=initial,idle_24=idle,
            idle_cpu_ms_2s=idle["cpu_ms"]-before["cpu_ms"],search_24MiB=after,
            search_ms=elapsed,search_cpu_ms=after["cpu_ms"]-idle["cpu_ms"],
            search_read=after["rchar"]-idle["rchar"],search_write=after["wchar"]-idle["wchar"],
            encrypted_book_bytes=stored)),flush=True)
        assert idle["Threads"]==initial["Threads"] and idle["direct_children_sample"]==0
        assert idle["cpu_ms"]-before["cpu_ms"]<=25
        if "STUDIO_AGENT_PEAK_KIB" in os.environ:
            assert 0<after["VmHWM"]<=int(os.environ["STUDIO_AGENT_PEAK_KIB"])

if __name__=="__main__":
    for i in range(3):
        with tempfile.TemporaryDirectory() as tmp:
            run(Path(tmp).resolve())
