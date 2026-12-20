"""Two real server wake cycles with a cached dense index, no browser or external routes."""
import json
import os
import socket
import time
from local_model import stats
from semantic_fixture import studio
from semantic_quality import model

assert {name for _,name in socket.if_nameindex()}=={"lo"}
os.environ["STUDIO_EMBED_SLEEP"]="1"
with model() as (port,proc,report),studio() as app:
    ref=app.add("Recovery","Lost files can be recovered from the latest snapshot in the recovery panel.")
    app.consent(True)
    opts=dict(port=port,model=report["format"],format=report["format"],allow_local=True,
              sources=[ref],min_similarity_milli=300)
    report["cycles"]=[]
    for index in range(3):
        start=time.monotonic()
        result=app.use(dict(kind="hybrid",query="Yanlışlıkla sildiğim belgeleri nasıl geri getirebilirim?",embedding=opts))
        assert result["hits"][0]["id"]==ref and result["hits"][0]["line"]==1
        assert result["embedding"]["cached"]==(index>0)
        elapsed=round((time.monotonic()-start)*1000)
        active=stats(proc)
        time.sleep(4)
        idle=stats(proc)
        report["cycles"].append(dict(ms=elapsed,active=active,idle=idle,cached=index>0,
                                     correct=True,melissa=stats(app.process)))
        if cap:=os.environ.get("STUDIO_EMBED_SLEEP_KIB"):
            assert idle["VmRSS"]<=int(cap),idle
    print(json.dumps(report,indent=2))
