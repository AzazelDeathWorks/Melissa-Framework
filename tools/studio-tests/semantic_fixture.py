"""Private, short-lived local Studio instance for integration tests."""
from local_model import launch
from contextlib import contextmanager
import http.client
import json
import os
from pathlib import Path
import re
import tempfile

class Studio:
    def __init__(self,proc):
        self.process=proc
        link=re.search(r"127\.0\.0\.1:(\d+)/#token=([a-f0-9]+)",proc.stdout.readline())
        assert link
        self.port=int(link[1])
        self.token=link[2]
        self.view=self.post("library",dict(action="list"))
    def post(self,route,payload,expect=200):
        conn=http.client.HTTPConnection("127.0.0.1",self.port,timeout=150)
        try:
            conn.request("POST","/api/"+route,json.dumps(payload,ensure_ascii=False).encode(),{
                "Content-Type":"application/json","X-Melissa-Token":self.token})
            resp=conn.getresponse()
            answer=json.loads(resp.read())
            assert resp.status==expect,(resp.status,expect,answer.get("error"))
            return answer.get("data") if expect==200 else answer.get("kind")
        finally:
            conn.close()
    def use(self,op,expect=200):
        return self.post("library",dict(action="use",operation=op,
                          project=self.view["project"],revision=self.view["revision"]),expect)
    def add(self,title,text,version=""):
        self.view=self.use(dict(kind="import",title=title,text=text,version=version,html=False))
        return self.view["sources"][-1]["id"]
    def consent(self,enabled):
        self.post("settings/consent",dict(api_consent=enabled))

@contextmanager
def studio():
    binary=Path(os.environ["MELISSA_BIN"]).resolve(strict=True)
    with tempfile.TemporaryDirectory() as tmp:
        base=Path(tmp).resolve()
        project=base/"Belgeler"/"Kılavuzlar"
        project.mkdir(parents=True)
        with launch([binary,"--home",base/"profile","gui","--no-open","--workspace",project],base,True) as proc:
            instance=Studio(proc)
            try:
                yield instance
            finally:
                instance.post("shutdown",{})
                proc.wait(12)
