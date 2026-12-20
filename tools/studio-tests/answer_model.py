"""K10, with an explicit local Chat Completions GGUF and an isolated archive."""
import http.client
import json
import os
from pathlib import Path
import socket
import subprocess
import time
from local_model import launch, sha, stats
from semantic_fixture import studio

def sent():
    line=next(row for row in Path("/proc/net/dev").read_text().splitlines() if row.lstrip().startswith("lo:"))
    return int(line.split(":")[1].split()[8])

binary,server,weights=(Path(os.environ[k]).resolve(strict=True) for k in
                       ("MELISSA_BIN","LLAMA_SERVER","LOCAL_GGUF"))
context=int(os.environ.get("STUDIO_ANSWER_CONTEXT","4096"))
assert context in (512,1024,2048,4096)
report=dict(context=context,binary_sha256=sha(binary),server_sha256=sha(server),weights_sha256=sha(weights))
with socket.socket() as sock:
    sock.bind(("127.0.0.1",0))
    port=sock.getsockname()[1]
name="studio-local-test"
sleep_test=os.environ.get("STUDIO_ANSWER_SLEEP")=="1"
if sleep_test:
    cmd=[binary,"local-server","--server",server,"--model",weights,"--alias",name,
         "--kind","chat","--context",str(context),"--idle-seconds","2","--port",str(port)]
else:
    cmd=[server,"--offline","--no-ui","--no-slots","--model",weights,"--alias",name,
         "--host","127.0.0.1","--port",str(port),"-c",str(context),"-t","2","-np","1","-ngl","0"]
model_env=dict(os.environ,STUDIO_TEST_MARKER="PRIVATE_TEST_MARKER")
start=time.monotonic()
with launch(cmd,Path.cwd(),env=model_env) as model, studio() as app:
    while True:
        if time.monotonic()-start>45 or model.poll() is not None:
            raise RuntimeError("model unavailable")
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
    report["ready_ms"]=round(1000*(time.monotonic()-start))
    if sleep_test:
        root=Path("/proc")/str(model.pid)
        assert (root/"exe").resolve()==server and b"STUDIO_TEST_MARKER=" not in (root/"environ").read_bytes()
        report["launcher_replaced"]=True
        report["test_environment_cleared"]=True
    app.post("settings/provider/save",dict(provider_id="local",model=name,
        base_url=f"http://127.0.0.1:{port}/v1",protocol="openai_chat_completions",
        credential_mode="none",context_tokens=context,max_output_tokens=128,
        input_usd_per_1m="0",output_usd_per_1m="0",api_consent=True))
    body="Deneme projesinin sürüm kodu MENEKŞE-482 olarak belirlendi."
    ref=app.add("Dağıtım rehberi","Yerel kurulum\n\n"+body+"\n\nDiğer ayarlar","v2.1")
    app.add("Özel notlar","PRIVATE data")
    loopback=sent()
    report["before"]=dict(melissa=stats(app.process),model=stats(model))
    def search():
        return app.use(dict(kind="search",query="sürüm kodu"))
    hit=search()["hits"][0]
    assert hit["id"]==ref and hit["line"]==3 and hit["excerpt"]==body
    q={k:hit[k] for k in ("id","digest","line","offset","excerpt")}
    op=dict(kind="answer",request=dict(**q,model_id=app.view["answer_model"]["id"],
                                      question="Sürüm kodu nedir?",allow_once=True))
    start=time.monotonic()
    result=app.use(op)
    report["answer_ms"]=round(1000*(time.monotonic()-start))
    assert result["answer"] and "MENEKŞE-482" in result["answer"]["text"],result
    assert result["citation"]==q and result["model"]==name and result["model_calls"]==1
    report.update(answer=result["answer"],line=hit["line"],model=result["model"],
                  input_tokens=result["input_tokens"],output_tokens=result["output_tokens"])
    app.use(op,409)
    app.view=app.post("library",dict(action="list"))
    assert not search()["cold"]
    page=app.use(dict(kind="open",id=ref,digest=hit["digest"],offset=result["answer"]["offset"]))
    assert page["line"]==3 and page["text"].startswith(result["answer"]["text"])
    # Read the same citation from the separate CLI process. No second inference.
    args=app.process.args
    cli=[binary,"--home",args[2],"--json","library","--stdin","--workspace",args[-1]]
    req=dict(action="use",project=app.view["project"],revision=app.view["revision"],
             operation=dict(kind="open",id=ref,digest=hit["digest"],offset=hit["offset"]))
    cli_result=json.loads(subprocess.check_output(cli,input=json.dumps(req),text=True,timeout=10))
    assert cli_result["line"]==3 and cli_result["text"].startswith(body)
    report.update(replay_blocked=True,verified_reopen=True,warm_index=True,cli_reopen=True,
        after=dict(melissa=stats(app.process),model=stats(model)))
    report["loopback_tx_bytes"]=sent()-loopback
    time.sleep(1)
    report["idle_after_1s"]=dict(melissa=stats(app.process),model=stats(model))
    if sleep_test:
        time.sleep(3)
        report["idle_after_4s"]=dict(melissa=stats(app.process),model=stats(model))
        repeats=int(os.environ.get("STUDIO_WAKE_CYCLES","1"))
        assert 1<=repeats<=50
        report["wake_cycles"]=[]
        for i in range(repeats):
            start=time.monotonic()
            second=app.use(op)
            ms=round(1000*(time.monotonic()-start))
            assert second["answer"]==result["answer"] and second["citation"]==result["citation"]
            assert second["model"]==name and second["model_calls"]==1
            app.use(op,409)
            app.view=app.post("library",dict(action="list"))
            assert not search()["cold"]
            active=dict(melissa=stats(app.process),model=stats(model))
            time.sleep(4)
            idle=dict(melissa=stats(app.process),model=stats(model))
            assert idle["model"]["VmRSS"]<active["model"]["VmRSS"]/2
            report["wake_cycles"].append(dict(ms=ms,verified=True,active=active,idle=idle,
                                               input_tokens=second["input_tokens"],output_tokens=second["output_tokens"]))
        if cap:=os.environ.get("STUDIO_MODEL_SLEEP_KIB"):
            for phase in [report["idle_after_4s"]]+[r["idle"] for r in report["wake_cycles"]]:
                assert phase["model"]["VmRSS"]<=int(cap),phase
    if os.environ.get("STUDIO_ANSWER_BROWSER")=="1":
        # An explicit second authorization from the separate CLI process.
        req.update(operation=op,revision=app.view["revision"])
        res=json.loads(subprocess.check_output(cli,input=json.dumps(req),text=True,timeout=45))
        assert res["answer"]==result["answer"] and res["citation"]==result["citation"]
        assert res["model"]==name and res["revision"]==app.view["revision"]+1
        app.use(op,409)
        report["cli_answer_parity"]=True
        link=f"http://127.0.0.1:{app.port}/#token={app.token}"
        report["browser"]=json.loads(subprocess.check_output(
            ["node",Path(__file__).with_name("answer.cjs")],input=link,text=True,timeout=110))
    print(json.dumps(report,ensure_ascii=False,indent=2))
