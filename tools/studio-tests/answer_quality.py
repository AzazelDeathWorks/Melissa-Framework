"""Small hand-written Turkish quotation check. Not part of the 12 fixed coding tasks."""
import http.client
import json
import os
from pathlib import Path
import socket
import time
from local_model import launch,sha,stats
from semantic_fixture import studio

# A user has deliberately selected the passage, including in insufficient cases.
# Score the extracted span separately from retrieval. Use no judge model.
cases=[
    ("Otobüs","Otobüs terminalden her sabah 07.45'te kalkar.","Otobüs ne zaman kalkar?","07.45"),
    ("Kütüphane","Kütüphane pazar günleri kapalıdır.","Kütüphane hangi gün kapalıdır?","pazar"),
    ("İade","İade süresi 14 gündür.","İade süresi kaç gündür?","14"),
    ("Yazıcı","Yazıcı kuyruğu için varsayılan port 631 olarak ayrıldı.","Yazıcı kuyruğu portu kaçtır?","631"),
    ("Etiket","Etiket rengi turuncu olmalıdır.","Etiket hangi renk olmalıdır?","turuncu"),
    ("Bilet","Bilet satış noktası giriş katındadır.","Bilet satış noktası hangi kattadır?","giriş"),
    ("Kurulum","Kurulum dosyasının adı kurulum.tar.gz olarak değişti.","Kurulum dosyasının adı nedir?","kurulum.tar.gz"),
    ("Arama","Arama dizinini yenilemek için Ctrl+R tuşlarına basın.","Arama dizinini hangi kısayol yeniler?","Ctrl+R"),
    ("Ödeme","Ödeme ekranındaki hata kodu PAY_2187 olarak kaydedildi.","Ödeme ekranının hata kodu nedir?","PAY_2187"),
    ("Kota","Kota sınırı kullanıcı başına 25 MiB olarak belirlendi.","Kota sınırı ne kadar?","25 MiB"),
    ("Toplantı","Toplantı B-12 salonunda yapılacak.","Toplantı hangi salonda yapılacak?","B-12"),
    ("Uçuş","Uçuş numarası TK703 olarak görünüyor.","Uçuş numarası nedir?","TK703"),
    ("Çalışma","Çalışma alanına giriş kartla yapılır.","Çalışma alanı saat kaçta kapanır?",None),
    ("Hizmet","Hizmet başvurusu çevrimiçi yapılabilir.","Hizmet bedeli ne kadar?",None),
    ("Depo","Depo girişindeki lambalar yenilendi.","Depo kapasitesi kaç ton?",None),
    ("Görev","Görev listesi her gün yenilenir.","Görev listesinden kim sorumlu?",None),
    ("Ürün","Ürünler kraft kâğıda sarılır.","Ürünün üretim tarihi nedir?",None),
    ("Paket","Paket dağıtıma çıktı.","Paketin takip numarası nedir?",None)
]
assert {name for _,name in socket.if_nameindex()}=={"lo"}
binary,server,weights=(Path(os.environ[k]).resolve(strict=True) for k in ("MELISSA_BIN","LLAMA_SERVER","LOCAL_GGUF"))
with socket.socket() as sock:
    sock.bind(("127.0.0.1",0))
    port=sock.getsockname()[1]
name="local-qa"
rows=[]
cmd=[binary,"local-server","--server",server,"--model",weights,"--alias",name,
    "--kind","chat","--context","1024","--idle-seconds","30","--port",str(port)]
with launch(cmd,Path.cwd()) as model,studio() as app:
    start=time.monotonic()
    while time.monotonic()-start<30 and model.poll() is None:
        conn=http.client.HTTPConnection("127.0.0.1",port,timeout=2)
        try:
            conn.request("GET","/health")
            if conn.getresponse().status==200:
                break
        except OSError:
            pass
        finally:
            conn.close()
        time.sleep(.1)
    else:
        raise RuntimeError("local model offline")
    app.post("settings/provider/save",dict(provider_id="local",model=name,
        base_url=f"http://127.0.0.1:{port}/v1",protocol="openai_chat_completions",
        credential_mode="none",context_tokens=1024,max_output_tokens=128,
        input_usd_per_1m="0",output_usd_per_1m="0",api_consent=True))
    ref=app.add("Deneme","\n\n".join(t[1] for t in cases))
    for i,(term,source,question,expected) in enumerate(cases):
        search=app.use(dict(kind="search",query=term))
        hit=next(h for h in search["hits"] if h["excerpt"]==source)
        assert hit["id"]==ref and hit["line"]==1+2*i and search["cold"]==(i==0)
        request={k:hit[k] for k in ("id","digest","offset","line","excerpt")}
        start=time.monotonic()
        result=app.use(dict(kind="answer",request=dict(**request,question=question,
                            allow_once=True,model_id=app.view["answer_model"]["id"])))
        app.view["revision"]=result["revision"]
        assert result["citation"]==request and result["model_calls"]==1
        answer=result["answer"]["text"] if result["answer"] else None
        assert answer is None or answer in source
        ok=(expected in (answer or "")) if expected else answer is None
        rows.append(dict(question=question,source=source,expected=expected,text=answer,
                    contains_expected_or_abstained=ok,input_tokens=result["input_tokens"],
                    output_tokens=result["output_tokens"],ms=round(1000*(time.monotonic()-start))))
    print(json.dumps(dict(rows=rows,model_sha256=sha(weights),binary_sha256=sha(binary),server_sha256=sha(server),
          correct_span=sum(r["contains_expected_or_abstained"] for r in rows if r["expected"]),
          correct_abstain=sum(r["contains_expected_or_abstained"] for r in rows if not r["expected"]),
          literal_match=sum(r["expected"]==r["text"] for r in rows if r["expected"]),
          model=stats(model),service=stats(app.process)),ensure_ascii=False,indent=2))
