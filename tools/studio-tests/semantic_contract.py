"""Loopback protocol fixture. No real model needed. Assertions use only test data."""
import http.server
import json
import threading
import concurrent.futures
from semantic_fixture import studio

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass
    def reply(self,obj,status=200):
        self.send_response(status)
        self.send_header("Content-Type","application/json")
        self.end_headers()
        try:
            self.wfile.write(json.dumps(obj).encode())
        except (BrokenPipeError,ConnectionResetError):
            pass
    def do_GET(self):
        assert self.path=="/v1/models"
        seen.append("models")
        if mode=="redirect":
            self.send_response(302)
            self.send_header("Location","/unapproved")
            self.end_headers()
            return
        self.reply(dict(data=[dict(object="model",id="changed" if mode=="alias" else "fixed",meta=dict(n_embd=16 if mode=="metadata" else 8))]))
    def do_POST(self):
        assert self.path=="/v1/embeddings" and "Authorization" not in self.headers
        body=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        texts=body["input"]
        assert body["model"]=="fixed" and "PRIVATE" not in str(texts)
        seen.append(texts)
        if mode=="slow":
            started.set()
            release.wait(8)
        data=[]
        for i,s in enumerate(texts):
            v=[0]*8
            v[0 if "kaybolan" in s or "restore" in s else 1]=1
            if mode=="zero":
                v=[0]*8
            elif mode=="change" and s=="Melissa":
                v=[1]+[0]*7
            if mode=="dimension":
                v.pop()
            data.append(dict(index=0 if mode=="index" else i,embedding=v))
        self.reply(dict(model=("other" if mode=="swap" else "fixed"),object="list",data=data,
            usage=dict(prompt_tokens=0 if mode=="usage" else 10,total_tokens=10)))

seen=[]
started,release=threading.Event(),threading.Event()
mode="normal"
with http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler) as server,studio() as app:
    worker=threading.Thread(target=server.serve_forever,daemon=True)
    worker.start()
    ref=app.add("Plan","Silinenler restore\n\nYazma izni\n\nYük azaltma","v2.0")
    other=app.add("Private","PRIVATE content")
    opts=dict(port=server.server_port,model="fixed",format="bge_m3",allow_local=True,
              sources=[ref],min_similarity_milli=600)
    def search(query="kaybolan veriler",expect=200,**extra):
        return app.use(dict(kind="hybrid",query=query,embedding={**opts,**extra}),expect)
    search(expect=403)
    app.consent(True)
    search(allow_local=False,expect=403)
    search(sources=[],expect=400)
    search(sources=[ref,ref],expect=400)
    search(sources=["stale"],expect=409)
    search(port=80,expect=400)
    search(model="http://host?secret",expect=400)
    assert not seen
    print("ok 1 - consent, source identity and port checked before connect")
    first=search()
    assert first["hits"][0]["line"]==1 and not first["hits"][0]["lexical"]
    assert len(first["hits"])==1 and first["model_calls"]==2
    assert first["embedding"]["vector_bytes"]==24
    again=search()
    assert again["hits"]==first["hits"] and again["embedding"]["cached"] and again["model_calls"]==1
    assert [v for v in seen if isinstance(v,list) and "Silinenler restore" in v]==[["Silinenler restore","Yazma izni","Yük azaltma"]]
    for query in ("kaybolan ERR-93","kaybolan file.rs","kaybolan v1.8"):
        assert search(query)["hits"]==[]
    print("ok 2 - selected document only, int8 cache reuse, identifiers stay exact")
    for mode in ("index","zero","usage","dimension","swap","alias","redirect","change","metadata"):
        before=len(seen)
        result=search(expect={"change":409,"metadata":409,"redirect":503}.get(mode,422))
        assert len(seen)==before+(1 if mode in ("alias","redirect","metadata") else 2)
    print("ok 3 - bad replies, redirect, alias change, drift, no alternate model or replay")
    mode="slow"
    with concurrent.futures.ThreadPoolExecutor(1) as pool:
        for action in ("release","revoke","delete"):
            started.clear()
            release.clear()
            saved=len(seen)
            req=pool.submit(search,expect=409)
            assert started.wait(7)
            if action=="release":
                app.post("library/release",{})
            if action=="revoke":
                app.consent(False)
            if action=="delete":
                app.view=app.use(dict(kind="remove",id=ref))
            release.set()
            req.result(7)
            assert len(seen)==saved+2
            if action=="revoke":
                search(expect=403)
                app.consent(True)
    mode="normal"
    search(expect=409)
    assert app.use(dict(kind="search",query="restore"))["hits"]==[]
    print("ok 4 - close, consent revocation and deletion all stop further batches and stale results")
    server.shutdown()
