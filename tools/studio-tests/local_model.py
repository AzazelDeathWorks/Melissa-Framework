"""Optional Linux integration test. Only explicitly supplied local files, a
temporary project and two numeric loopback addresses. No user settings."""
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import time
from contextlib import contextmanager

def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def stats(proc):
    root = Path("/proc") / str(proc.pid)
    fields = {}
    for name in ("status", "io"):
        for line in (root / name).read_text().splitlines():
            key, _, val = line.partition(":")
            if key in ("VmRSS", "VmHWM", "Threads", "rchar", "wchar", "read_bytes", "write_bytes"):
                fields[key] = int(val.split()[0])
    times = (root / "stat").read_text().rsplit(")", 1)[1].split()
    fields["cpu_ms"] = sum(map(int, times[11:13])) * 1000 // os.sysconf("SC_CLK_TCK")
    fields["direct_children_sample"] = 0
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            ppid = int(stat.read_text().rsplit(")", 1)[1].split()[1])
            fields["direct_children_sample"] += int(ppid == proc.pid)
        except (OSError, ValueError, IndexError):
            continue
    return fields

@contextmanager
def launch(cmd, cwd, pipe=False, env=None):
    proc = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.PIPE if pipe else subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL, text=True, env=env)
    try:
        yield proc
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(8)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()

def test(root):
    binary, server, weights = (Path(os.environ[key]).resolve(strict=True)
                               for key in ("MELISSA_BIN","LLAMA_SERVER","LOCAL_GGUF"))
    report = {"binary_sha256":sha(binary), "weights_sha256":sha(weights),
              "server_sha256":sha(server), "network":"loopback", "browser":False}
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    name = "studio-local-test"
    source = root / "source"
    source.mkdir()
    sample = source / "version.txt"
    sample.write_text("Project code: LARCH482\n")
    home = root / "home"
    start = time.monotonic()
    with launch([server, "--offline","--no-ui","--no-slots","--model",weights,
                 "--alias", name,"--host","127.0.0.1","--port",str(port),
                 "-c","4096","-t","2","-np","1","-ngl","0"],root) as model:
        while True:
            if model.poll() is not None or time.monotonic() - start > 45:
                raise RuntimeError("Local server failed to start")
            try:
                conn = http.client.HTTPConnection("127.0.0.1",port,timeout=2)
                conn.request("GET","/health")
                if conn.getresponse().status == 200:
                    break
            except OSError:
                pass
            finally:
                conn.close()
            time.sleep(0.1)
        report["model_ready_ms"] = round((time.monotonic()-start)*1000)
        with launch([binary,"--home",home,"gui","--no-open","--workspace",source],root,True) as app:
            link = re.search(r"127\.0\.0\.1:(\d+)/#token=([a-f0-9]+)", app.stdout.readline())
            assert link
            def post(path, payload, code=200):
                conn = http.client.HTTPConnection("127.0.0.1",int(link[1]),timeout=75)
                try:
                    conn.request("POST", "/api/"+path, json.dumps(payload),
                                 {"Content-Type":"application/json","X-Melissa-Token":link[2]})
                    response = conn.getresponse()
                    result = json.loads(response.read())
                    assert response.status == code, (response.status,result.get("error"))
                    return result.get("data")
                finally:
                    conn.close()
            post("settings/provider/save",dict(provider_id="local",model=name,
                 base_url=f"http://127.0.0.1:{port}/v1",protocol="openai_chat_completions",
                 credential_mode="none",context_tokens=4096,max_output_tokens=128,
                 input_usd_per_1m="0",output_usd_per_1m="0",api_consent=True))
            view = post("agents",{"action":"list"})
            def request(op):
                return dict(action="change",project=view["project"],revision=view["revision"],operation=op)
            view = post("agents",request(dict(kind="create",name="Yerel",search=True,runs=2,
                        model_id=view["local_model"]["id"],output_tokens=64)))
            agent = view["agents"][0]["id"]
            view = post("agents",request(dict(kind="note",agent=agent,note="Prefer short answers.")))
            report["before"] = {"melissa": stats(app), "model":stats(model)}
            job = request(dict(kind="run",agent=agent,query="Project code",
                        question="What is the project code? Return only the code.", delay_seconds=0))
            start = time.monotonic()
            view = post("agents",job)
            report["request_ms"] = round((time.monotonic()-start)*1000)
            report["after"] = {"melissa":stats(app),"model":stats(model)}
            result = view["jobs"][0]
            assert result["status"] == "completed", result.get("error")
            report["result"] = result["result"]
            assert report["result"]["hits"][0]["line"] == 1
            assert report["result"]["answer"]["model"] == name
            report["expected_code_present"] = "LARCH482" in report["result"]["answer"]["text"]
            post("agents", job, 409)
            post("settings/consent",dict(api_consent=False))
            post("agents",request(job["operation"]),403)
            view = post("agents",{"action":"list"})
            assert len(view["jobs"])==1 and view["agents"][0]["remaining"]==1
            assert sample.read_text()=="Project code: LARCH482\n"
            report.update(replay_blocked=True,revocation_enforced=True,project_unchanged=True)
            if os.environ.get("STUDIO_AGENT_BROWSER") == "1":
                post("settings/consent",dict(api_consent=True))
                url = f"http://127.0.0.1:{link[1]}/#token={link[2]}"
                ui = Path(__file__).with_name("agent_model.cjs")
                report["browser"] = json.loads(subprocess.check_output(
                    ["node",ui], input=url, text=True, timeout=110))
                view = post("agents",{"action":"list"})
                assert len(view["jobs"])==2 and view["agents"][1]["remaining"]==9
            post("shutdown",{})
            app.wait(10)
        reopened=json.loads(subprocess.check_output([binary,"--home",home,"--json","agents",
                                "--workspace",source],timeout=10))
        assert reopened["jobs"]==view["jobs"]
        report["restart_preserved"]=True
    print(json.dumps(report,indent=2,ensure_ascii=False))

if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        test(Path(tmp).resolve())
