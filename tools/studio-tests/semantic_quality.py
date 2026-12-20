"""Opt-in benchmark with a supplied local embedding GGUF and llama-server.
The hand-written queries deliberately include paraphrases and two languages.
No network download, live credentials or user's profile are involved."""
from contextlib import contextmanager
import hashlib
import http.client
import json
import math
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
from local_model import launch,sha,stats
from semantic_fixture import studio

CASES=[
    ("Lost files can be recovered from the latest snapshot in the recovery panel.",
     "Yanlışlıkla sildiğim belgeleri nasıl geri getirebilirim?"),
    ("Travel reimbursement requires submitting all receipts to accounting by Friday.",
     "İş gezisinde harcadığım parayı almak için ne vermeliyim?"),
    ("The alarm can be silenced for one hour using the bell icon.",
     "Bildirim sesini geçici olarak kapatmak istiyorum"),
    ("A red battery indicator means the notebook needs to be plugged in.",
     "Dizüstü bilgisayarımı ne zaman şarja bağlamalıyım?"),
    ("Overnight train passengers may bring two pieces of luggage.",
     "Gece trenine kaç valiz alabilirim?"),
    ("Run the package manager fetch command while online to build without a connection later.",
     "İnternetsiz derleme için kütüphaneleri önceden nasıl indirebilirim?"),
    ("To increase text size, adjust the zoom level under accessibility.",
     "Yazılar çok ufak, nasıl büyütülür?"),
    ("Common shortcuts are listed in the keyboard section of preferences.",
     "Tuş kombinasyonlarını nereden öğrenebilirim?"),
    ("Cold weather can delay delivery of fresh produce by two days.",
     "Soğukta sebze kargom ne kadar gecikebilir?"),
    ("The office entrance is unlocked with an employee badge.",
     "Çalışanlar binaya girmek için ne kullanıyor?"),
    ("The shared printer is on the second floor next to the elevator.",
     "Çıktı almak için hangi kata gitmem gerekiyor?"),
    ("When a live meeting ends, its transcript appears in the organizer's mailbox.",
     "Toplantı dökümünü kime gönderiyorsunuz?"),
    ("Kayıp bir banka kartını uygulamadaki kartlar bölümünden dondurabilirsiniz.",
     "How can I suspend payments on a misplaced debit card?"),
    ("Kütüphanedeki ödünç kitapları iade etmeden önce bir hafta uzatma isteyebilirsiniz.",
     "Can I keep the borrowed books for another seven days?"),
    ("Aşırı ısınan işlemci, fan dönüş hızını otomatik olarak yükseltir.",
     "Why does my computer get louder when the CPU is hot?"),
    ("Yeni bir ekip üyesi eklemek için yöneticinin e-posta daveti göndermesi gerekir.",
     "Who can invite a new colleague to the team?"),
    ("Giriş parolanızı unutursanız telefonunuza gelen doğrulama kodunu kullanın.",
     "I forgot my password, where do I get the reset code?"),
    ("Bisikletler yalnızca arka bahçedeki kilitli alana bırakılmalıdır.",
     "Where is the bicycle parking area?"),
    ("Müşteri hizmetleri hafta içi dokuzdan akşam altıya kadar telefona yanıt verir.",
     "What are the opening hours for phone support?"),
    ("Gece modu gün batımında etkinleşir ve ekran parlaklığını azaltır.",
     "When does the display automatically dim?"),
    ("Taşınabilir belleği çıkarmadan önce güvenle kaldır düğmesine basın.",
     "What should I do before unplugging a USB drive?"),
    ("Veritabanının otomatik yedeği her gece saat üçte oluşturulur.",
     "At what hour is a copy of the database made?"),
    ("Ürün kutusunun üzerindeki seri numarası garanti kaydı için gereklidir.",
     "Which number is needed to register a warranty?"),
    ("Sürüm yükseltmesinden sonra uygulamayı yeniden başlatmak gerekir.",
     "What must be restarted after upgrading the software?"),
]
ABSENT=["What do dolphins eat?", "Mars yüzeyindeki sıcaklık kaç derece?", "Who founded the Roman Empire?",
        "Arıların bal yapma süreci nasıl işler?", "How can I solve ERR-314?", "Sürüm v9.7.4 nasıl kurulur?",
        "Where is parse_input.rs?", "BK-719 numaralı kaydın sahibi kim?"]

def request(port,route,body=None):
    c=http.client.HTTPConnection("127.0.0.1",port,timeout=25)
    try:
        c.request("GET" if body is None else "POST",route,json.dumps(body) if body else None,
                  {"Content-Type":"application/json"})
        resp=c.getresponse()
        if resp.status!=200: raise RuntimeError("Model not ready")
        return json.loads(resp.read())
    finally:
        c.close()

@contextmanager
def model():
    server=Path(os.environ["LLAMA_SERVER"]).resolve(strict=True)
    weights=Path(os.environ["EMBED_GGUF"]).resolve(strict=True)
    name=os.environ["EMBED_FORMAT"]
    context=os.environ.get("EMBED_CTX","512")
    pool={"qwen3":"last","bge_m3":"cls"}[name]
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    meta=dict(format=name,context=int(context),model_sha256=sha(weights),server_sha256=sha(server),gguf_bytes=weights.stat().st_size,
              binary_sha256=sha(Path(os.environ["MELISSA_BIN"])))
    with tempfile.TemporaryDirectory() as d:
        start=time.perf_counter()
        command=[server,"--host","127.0.0.1","--port",str(port),"-m",weights,"--embedding",
                     "--pooling",pool,"--alias",name,"--offline","--no-ui","-np","1","-t","2",
                     "-ngl","0","-c",context,"-b",context,"-ub",context]
        if os.environ.get("STUDIO_EMBED_SLEEP")=="1":
            command=[os.environ["MELISSA_BIN"],"local-server","--server",server,"--model",weights,
                     "--alias",name,"--kind",name,"--context",context,"--idle-seconds","2","--port",str(port)]
        with launch(command,Path(d)) as proc:
            while time.perf_counter()-start<30:
                if proc.poll()!=None: raise RuntimeError("Embedding model failed to load")
                try:
                    if request(port,"/v1/models")["data"][0]["id"]==name:break
                except (OSError,RuntimeError):time.sleep(.1)
            else:raise TimeoutError()
            meta["model_ready_ms"]=round((time.perf_counter()-start)*1000,2)
            yield port,proc,meta

def compare_float(port,name):
    # Independent float32 API output, compared with per-row signed int8
    # approximations. This extra validation is outside the measured run.
    queries=[q for _,q in CASES]+ABSENT
    if name=="qwen3":
        queries=["Instruct: Given a user query, retrieve relevant passages that answer the query\nQuery:"+q for q in queries]
    texts=[p for p,_ in CASES]+queries
    vectors=[]
    for i in range(0,len(texts),8):
        body=request(port,"/v1/embeddings",{"model":name,"input":texts[i:i+8],"encoding_format":"float"})
        assert body["model"]==name
        vectors.extend(row["embedding"] for row in body["data"])
    def normalize(v):
        scale=math.sqrt(sum(x*x for x in v))
        return [x/scale for x in v]
    def approx(v):
        peak=max(map(abs,v))
        return normalize([int(math.copysign(int(abs(x)*127/peak+.5),x)) for x in v])
    def matrix(vecs):
        return [[sum(x*y for x,y in zip(q,v)) for v in vecs[:len(CASES)]] for q in vecs[len(CASES):]]
    full=matrix([normalize(v) for v in vectors])
    compact=matrix([approx(v) for v in vectors])
    def top(row):return row.index(max(row))
    return dict(nearest_cosine=[round(max(r),4) for r in full],
                target_cosine=[round(full[i][i],4) for i in range(len(CASES))],
                top_one_equal=sum(top(a)==top(b) for a,b in zip(full,compact)),
                comparisons=len(full),pairs=len(full)*len(CASES),
                max_absolute_cosine_error=round(max(abs(x-y) for a,b in zip(full,compact) for x,y in zip(a,b)),6),
                reference_hit_1=sum(top(row)==i for i,row in enumerate(full[:len(CASES)])))

def main():
    corpus="\n\n".join(t for t,_ in CASES)
    with model() as (port,proc,report), studio() as app:
        ref=app.add("Destek kılavuzu",corpus)
        app.add("Seçilmemiş belge","PRIVATE")
        app.consent(True)
        name=report["format"]
        cutoff=int(os.environ.get("EMBED_CUTOFF","300" if name=="qwen3" else "500"))
        opts=dict(model=name,format=name,port=port,allow_local=True,sources=[ref],min_similarity_milli=cutoff)
        report.update(corpus_sha256=hashlib.sha256(corpus.encode()).hexdigest(),min_similarity_milli=cutoff,
                      hand_labelled=True,blind_evaluation=False,browser=False,virtual_machine=False)
        def sample():return dict(melissa=stats(app.process),model=stats(proc))
        report["before"]=sample()
        results=[]
        total_tokens=0
        for i,q in enumerate([q for _,q in CASES]+ABSENT):
            start=time.perf_counter()
            ans=app.use(dict(kind="hybrid",query=q,embedding=opts))
            ms=round((time.perf_counter()-start)*1000,2)
            if i==0:
                report["cold_ms"]=ms
                report["cold"]=ans["embedding"]
                report["after_cold"]=sample()
            else:
                assert ans["embedding"]["cached"] and ans["model_calls"]==1
            assert ans["embedding"]["model"]==name and ans["passages"]==len(CASES)
            total_tokens+=ans["embedding"]["input_tokens"]
            rank=0
            for n,h in enumerate(ans["hits"],1):
                assert h["id"]==ref
                if i<len(CASES) and h["line"]==i*2+1:
                    opened=app.use(dict(kind="open",id=ref,digest=h["digest"],offset=h["offset"]))
                    assert opened["text"].startswith(CASES[i][0]) and opened["line"]==h["line"]
                    rank=n
                    break
            results.append(dict(query=q,ms=ms,rank=rank,first_cosine_milli=ans["hits"][0].get("similarity_milli") if ans["hits"] else None,
                                hits=len(ans["hits"]),first_line=ans["hits"][0]["line"] if ans["hits"] else None))
        report["after_warm"]=sample()
        app.post("library/release",{})
        report["released"]=sample()
        baseline=0
        for i,(_,q) in enumerate(CASES):
            v=app.use(dict(kind="search",query=q))
            baseline+=any(h["line"]==i*2+1 and h["id"]==ref for h in v["hits"])
        relevant=results[:len(CASES)]
        times=sorted(r["ms"] for r in results[1:])
        report.update(total_input_tokens=total_tokens,questions=len(relevant),
            lexical_hits=baseline,hybrid_first=sum(r["rank"]==1 for r in relevant),
            hybrid_hits=sum(r["rank"]>0 for r in relevant),
            hybrid_ndcg=round(sum(1/math.log2(1+r["rank"]) for r in relevant if r["rank"])/len(relevant),4),
            empty=sum(r["hits"]==0 for r in results[len(CASES):]),missing=len(ABSENT),
            warm_p95_ms=times[math.ceil(.95*len(times))-1],details=results)
        assert all(r["hits"]==0 for r in results[-4:])
        report["int8_vs_float"]=compare_float(port,name)
        print(json.dumps(report,ensure_ascii=False,indent=2))

if __name__=="__main__":main()
