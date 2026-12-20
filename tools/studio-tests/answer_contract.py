"""Local protocol tests. No model weights or external network required."""
import http.server
import json
import threading
import concurrent.futures
from semantic_fixture import studio

seen=[]
mode="exact"
started,release=threading.Event(),threading.Event()
quote="Sürüm kodu MELİSA-082 ve saat 03.15."
question="Sürüm kodu nedir?"

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass
    def send(self,value,status=200):
        self.send_response(status)
        self.send_header("Content-Type","application/json")
        if status==302:
            self.send_header("Location","/unexpected")
        self.end_headers()
        try:
            self.wfile.write(json.dumps(value).encode())
        except (BrokenPipeError,ConnectionResetError):
            pass
    def do_GET(self):
        seen.append("GET")
        assert self.path=="/v1/models" and "Authorization" not in self.headers
        if mode=="slow_get":
            started.set()
            release.wait(8)
        models=[dict(id="wrong" if mode=="alias" else "fixed",object="model")]
        if mode=="ambiguous":
            models+=models
        self.send(dict(data=models),302 if mode=="redirect" else 200)
    def do_POST(self):
        seen.append("POST")
        assert self.path=="/v1/chat/completions" and "Authorization" not in self.headers
        data=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert data["model"]=="fixed" and data["max_tokens"]==64 and "tools" not in data
        assert "PRIVATE" not in str(data) and len(data["messages"])==2
        assert json.loads(data["messages"][1]["content"])==dict(passage=quote,question=question)
        if mode=="slow_post":
            started.set()
            release.wait(8)
        text={"invented":"Unrelated PRIVATE","partial":"3.15","abstain":"NONE",
              "oversized":"x"*70000}.get(mode,"MELİSA-082")
        message=dict(role="assistant",content=text)
        if mode=="tool":
            message["tool_calls"]=[{"name":"test"}]
        choices=[dict(message=message,finish_reason="length" if mode=="truncated" else "stop")]
        usage=dict(prompt_tokens=4095 if mode=="overspend" else 85,
                   completion_tokens=65 if mode=="excess" else 3)
        self.send(dict(model="changed" if mode=="swap" else "fixed",choices=choices,usage=usage),
                  302 if mode=="post_redirect" else 200)

with http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler) as server,studio() as app:
    threading.Thread(target=server.serve_forever,daemon=True).start()
    def configure(model="fixed",price="0"):
        app.post("settings/provider/save",dict(provider_id="local",model=model,
            base_url=f"http://127.0.0.1:{server.server_port}/v1",protocol="openai_chat_completions",
            credential_mode="none",context_tokens=4096,max_output_tokens=64,
            input_usd_per_1m=price,output_usd_per_1m="0",api_consent=True))
    def refresh():
        app.view=app.post("library",dict(action="list"))
    configure(price="1")
    refresh()
    assert not app.view["answer_model"]
    configure()
    ref=app.add("PRIVATE title","PRIVATE first line\n\n"+quote+"\nPRIVATE tail")
    app.add("PRIVATE document","PRIVATE unrelated")
    def search():
        return app.use(dict(kind="search",query="sürüm kodu"))
    hit=search()["hits"][0]
    assert hit["id"]==ref and hit["excerpt"]==quote
    params={k:hit[k] for k in ("id","digest","offset","line","excerpt")}
    params.update(question=question,model_id=app.view["answer_model"]["id"],allow_once=True)
    def ask(expect=200,**extra):
        return app.use(dict(kind="answer",request={**params,**extra}),expect)
    ask(403,allow_once=False)
    ask(409,model_id="other")
    ask(409,offset=hit["offset"]+1)
    ask(409,line=1)
    ask(409,digest="wrong")
    ask(409,excerpt="changed")
    ask(400,excerpt=quote+"\nPRIVATE tail")
    ask(400,question="a"*1025)
    ask(400,excerpt="a"*321)
    app.consent(False)
    ask(403)
    app.consent(True)
    configure("changed")
    ask(409)
    configure()
    assert not seen
    print("ok 1 - price, consent, current model, UTF-8 location, exact bytes and bounds checked before connection")
    assert search()["hits"][0]==hit
    result=ask()
    assert result["citation"]["line"]==3 and result["answer"]["text"]=="MELİSA-082"
    assert result["answer"]["offset"]==hit["offset"]+len("Sürüm kodu ".encode())
    ask(409)
    assert seen==["GET","POST"]
    refresh()
    assert not search()["cold"]
    print("ok 2 - one approved excerpt, no other line, title or document, exact citation, no replay or reindex")
    for mode in ("invented","partial","abstain"):
        result=ask()
        assert result["answer"] is None and "PRIVATE" not in str(result)
        refresh()
    for mode in ("alias","ambiguous","redirect","post_redirect","swap","overspend","excess",
                 "tool","truncated","oversized"):
        saved=len(seen)
        ask(503 if "redirect" in mode else 422)
        ask(409)
        assert seen[saved:]==(["GET"] if mode in ("alias","ambiguous","redirect") else ["GET","POST"])
        refresh()
    print("ok 3 - unsupported text withheld, identity, redirects, limits, tools and failed request replay blocked")
    with concurrent.futures.ThreadPoolExecutor(1) as pool:
        for action in ("repeat","release","revoke","change","delete"):
            mode="slow_get" if action in ("release","revoke","change") else "slow_post"
            saved=len(seen)
            started.clear()
            release.clear()
            req=pool.submit(ask,200 if action=="repeat" else 409)
            assert started.wait(7)
            if action=="repeat":
                ask(409)
            if action=="release":
                app.post("library/release",{})
            if action=="revoke":
                app.consent(False)
            if action=="change":
                configure("changed")
            if action=="delete":
                refresh()
                app.use(dict(kind="remove",id=ref))
            release.set()
            req.result(7)
            assert seen[saved:]==(["GET"] if mode=="slow_get" else ["GET","POST"])
            if action=="revoke":
                app.consent(True)
            if action=="change":
                configure()
            refresh()
    assert not search()["hits"]
    server.shutdown()
    print("ok 4 - concurrent repeat, close, revocation, model switch and deletion interrupt stale work")
