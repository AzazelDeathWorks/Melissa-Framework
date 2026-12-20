"""Reproducible Linux lexical regression. Generated examples are not an
independent user relevance set. Uses the real authenticated loopback API."""
from local_model import launch, stats, sha
from pathlib import Path
import hashlib
import http.client
import json
import math
import os
import random
import re
import tempfile
import time

SEED = 84209
SOURCES = 40
ROWS = 2500
# Independent labels identify a passage and the exact source text, not its
# search rank. Each product appears in many topics, each topic across products.
PRODUCTS = ["IĞDIR", "Ankara", "İzmir", "Bursa", "Konya",
            "Atlas", "Aurora", "Orion", "Nova", "Lyra"]
TOPICS = [
    ("yedekleme", "backup", "Yedekleme gece başlar.", "A backup starts at midnight."),
    ("yetki", "permissions", "İzinler ekip yöneticisine bağlıdır.", "The owner grants permission."),
    ("kurtarma", "recovery", "Kurtarma için son kopyayı seçin.", "Restore the latest copy."),
    ("kurulum", "install", "Kurulum sırasında dil seçilir.", "Installation asks for a language."),
    ("bağlantı", "connection", "Bağlantı yeniden kurulur.", "Check the connection before retrying."),
    ("önbellek", "cache", "Önbellek kişisel alandadır.", "Caching only applies to local items."),
    ("bellek", "memory", "Bellek sınırı ayarlardan değişir.", "Limit memory in settings."),
    ("güncelleme", "upgrade", "Güncelleme her pazar yapılır.", "Update every Sunday."),
    ("iptal", "cancellation", "İptal isteği sırayı durdurur.", "Cancel before starting the queue."),
    ("ayarlar", "settings", "Ayarlar bu cihazda saklanır.", "Configuration is device specific."),
]

def dataset():
    rng = random.Random(SEED)
    places = iter(rng.sample(range(ROWS*SOURCES), 200))
    reserved, questions = {}, []
    def add(group, query, sentence, idx):
        assert idx not in reserved
        reserved[idx] = sentence
        questions.append((group,query,idx))
    for n, product in enumerate(PRODUCTS):
        for t,(tr,en,tr_text,en_text) in enumerate(TOPICS):
            turkish = (t+n)%2 == 0
            same = n%2 == 0
            label = product.title() if product != "IĞDIR" else "Iğdır"
            q = f"{label} için {tr} nasıl yapılır?" if turkish else f"How do I {en} in {label}?"
            sentence = product + " · " + (tr_text if turkish == same else en_text)
            add("tr" if turkish else "en",q,sentence,next(places))
    for i in range(50):
        code, module = f"ERR-{140+i//5}", f"part_{i%5}.rs"
        add("code", f"{code} {module}",f"{module} reports {code} during local queue validation.",next(places))
    for i in range(50):
        idx=next(places)
        symbol=f"save_state_{i}"
        add("version", f"{symbol} v3.{idx//ROWS}.0", f"Invoke {symbol} only after writing the initial record.",idx)
        other=((idx//ROWS+1)%SOURCES)*ROWS+idx%ROWS
        while other in reserved: other=(other+1)%(ROWS*SOURCES)
        reserved[other]=f"Invoke {symbol} during setup in this edition."
    for i in range(40):
        q = f"ERR-{140+i%10} part_{i+6}.rs" if i<20 else f"save_state_{i} v4.{i}.0"
        questions.append(("absent",q,None))
    rng.shuffle(questions)
    return reserved,questions

def render(index, reserved):
    if index in reserved:
        return reserved[index]
    if index%2:
        return f"Module {index:06} · Pending changes in queue {index%387} require confirmation before the next release."
    return f"Birim {index:06} · {index%417} numaralı sıradaki değişiklikler bir sonraki sürümden önce onay bekler."

def percentile(samples,p):
    return round(sorted(samples)[math.ceil(len(samples)*p)-1],3)

def measure(root):
    binary=Path(os.environ["MELISSA_BIN"]).resolve(strict=True)
    workspace=root/"project"
    workspace.mkdir()
    combined=os.environ.get("STUDIO_LIBRARY_WITH_CODE")=="1"
    if combined:
        for i in range(24):
            (workspace/f"note-{i}.txt").write_bytes(b"example text 01\n"*65536+
                (b"\nReleaseMarker\n" if i==17 else b""))
        (workspace/".env").write_text("ReleaseMarker=hidden")
    reserved,questions=dataset()
    assert len(questions)==240
    log={"binary_sha256":sha(binary),"seed":SEED,"synthetic":True,"engine":"lexical",
         "browser":False,"model":False,"virtual_machine":False,"transport":"HTTP loopback"}
    corpus=hashlib.sha256()
    start=time.perf_counter()
    with launch([binary,"--home",root/"state","gui","--no-open","--workspace",workspace],root,True) as app:
        link=re.search(r"127\.0\.0\.1:(\d+)/#token=([a-f0-9]+)",app.stdout.readline())
        assert link
        log["ready_ms"]=round((time.perf_counter()-start)*1000,3)
        def post(op=None,release=False,code=False):
            payload={} if release else dict(action="list") if not op else dict(
                action="use",project=view["project"],revision=view["revision"],operation=op)
            if code:
                payload=dict(query="releasemarker",workspace=str(workspace),transient=True)
            conn=http.client.HTTPConnection("127.0.0.1",int(link[1]),timeout=90)
            try:
                conn.request("POST","/api/workspace/search" if code else "/api/library"+("/release" if release else ""),
                             json.dumps(payload,ensure_ascii=False).encode(),
                             {"Content-Type":"application/json","X-Melissa-Token":link[2]})
                resp=conn.getresponse()
                data=json.loads(resp.read())
                assert resp.status==200,(resp.status,data.get("error"))
                return data["data"]
            finally:
                conn.close()
        def sample():
            record=stats(app)
            io=Path(f"/proc/{app.pid}/io").read_text()
            for k in ("read_bytes","write_bytes"):
                record[k]=int(re.search("^"+k+r": (\d+)$",io,re.MULTILINE)[1])
            return record
        def search(q):
            start=time.perf_counter()
            res=post(dict(kind="search",query=q))
            elapsed=(time.perf_counter()-start)*1000
            assert res["network_calls"]==res["model_calls"]==0
            assert res["passages"]==ROWS*SOURCES
            return res,elapsed
        view=post()
        log["before"]=sample()
        for n in range(SOURCES):
            text="\n\n".join(render(i,reserved) for i in range(n*ROWS,(n+1)*ROWS))
            corpus.update(text.encode())
            view=post(dict(kind="import",html=False,title=f"Rehber {n}",version=f"v3.{n}.0",text=text))
        log.update(corpus_sha256=corpus.hexdigest(),sources=len(view["sources"]),passages=SOURCES*ROWS,
                   plain_bytes=view["bytes"],stored_bytes=sum(p.stat().st_size for p in
                    (root/"state"/"projects").rglob("*.enc")))
        log["after_import"]=sample()
        cold,elapsed=search("Iğdır yedekleme")
        assert cold["cold"]
        log["cold_ms"]=round(elapsed,3)
        log["after_cold"]=sample()
        times,ranks,details=[],{},[]
        correct,absent=0,0
        for group,q,idx in questions:
            result,ms=search(q)
            assert not result["cold"]
            times.append(ms)
            hits=result["hits"]
            rank=0
            if idx is None:
                absent+=int(not hits)
            else:
                doc=view["sources"][idx//ROWS]
                for pos,h in enumerate(hits,1):
                    if (h["id"],h["line"])!=(doc["id"],(idx%ROWS)*2+1):
                        continue
                    rank=pos
                    proof=post(dict(kind="open",id=h["id"],digest=h["digest"],offset=h["offset"]))
                    correct+=int(proof["source"]["digest"]==doc["digest"] and proof["line"]==h["line"]
                                  and proof["text"].startswith(reserved[idx]) and h["excerpt"]==reserved[idx])
                    break
                ranks.setdefault(group,[]).append(rank)
            details.append(dict(group=group,query=q,index=idx,rank=rank,hits=len(hits),ms=round(ms,3)))
        log["after_queries_and_reopens"]=sample()
        all_ranks=sum(ranks.values(),[])
        log.update(hit_at_10=sum(bool(r) for r in all_ranks)/200,
                   ndcg_at_10=round(sum(1/math.log2(r+1) for r in all_ranks if r)/200,5),
                   by_group={g:sum(bool(r) for r in values) for g,values in ranks.items()},
                   correct_reopens=correct,empty_for_absent=absent,
                   warm_ms=dict(median=percentile(times,.5),p95=percentile(times,.95),max=percentile(times,1)))
        log["broad_ms"]={q:round(search(q)[1],3) for q in ("module","sürüm","queue","izin")}
        log["after_broad"]=sample()
        if combined:
            start=time.perf_counter()
            files=post(code=True)
            log["project_ms"]=round((time.perf_counter()-start)*1000,3)
            assert len(files["hits"])==1 and files["hits"][0]["path"]=="note-17.txt"
            assert files["hits"][0]["excerpt"]=="ReleaseMarker"
            log["with_24MiB_project"]=sample()
        assert post(release=True)["released"]
        log["after_release"]=sample()
        time.sleep(2)
        log["idle"]=sample()
        log["idle_cpu_ms_2s"]=log["idle"]["cpu_ms"]-log["after_release"]["cpu_ms"]
        rebuilt,_=search("Iğdır yedekleme")
        assert rebuilt["cold"] and cold["hits"]==rebuilt["hits"]
        log["rebuilt"]=sample()
        print(json.dumps(log,indent=2,ensure_ascii=False),flush=True)
        if "STUDIO_DETAILS" in os.environ:
            Path(os.environ["STUDIO_DETAILS"]).write_text(json.dumps(details,ensure_ascii=False,indent=2))
        assert len(all_ranks)==200 and log["hit_at_10"]>=.90
        assert absent==40 and correct==sum(bool(r) for r in all_ranks)
        assert log["warm_ms"]["p95"]<=750
        assert log["idle_cpu_ms_2s"]<=25 and not log["idle"]["direct_children_sample"]
        if "STUDIO_LIBRARY_IDLE_KIB" in os.environ:
            assert log["idle"]["VmRSS"]<=int(os.environ["STUDIO_LIBRARY_IDLE_KIB"])
        if "STUDIO_LIBRARY_PEAK_KIB" in os.environ:
            assert log["rebuilt"]["VmHWM"]<=int(os.environ["STUDIO_LIBRARY_PEAK_KIB"])

if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        measure(Path(tmp).resolve())
