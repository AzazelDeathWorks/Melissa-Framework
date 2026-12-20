"""Exercise a manual binary change in a private Linux test directory only.
Usage: python3 local_upgrade.py OLD.tar.gz NEW.tar.gz"""
import hashlib
import json
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream,"sha256").hexdigest()

def extract(bundle,path):
    path.mkdir()
    with tarfile.open(bundle) as tf:
        tf.extractall(path,filter="data")
    tree=path/"Melissa-Studio"
    subprocess.run(["sha256sum","-c","--quiet","SHA256SUMS"],check=True,cwd=tree)
    return tree/"melissa"

with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp).resolve()
    old,new=(extract(Path(pkg).resolve(),root/name) for pkg,name in zip(sys.argv[1:],("old","new")))
    assert digest(old)!=digest(new)
    project=root/"work"
    project.mkdir()
    file=project/"istanbul.txt"
    file.write_text("Aralık kayıtları\n",encoding="utf-8")
    original=digest(file)
    home=root/"profile"
    def call(binary,*args,op=None,failed=False):
        r=subprocess.run([binary,"--home",home,"--json",*args],input=json.dumps(op) if op else None,
                         text=True,capture_output=True,timeout=25)
        if failed:
            assert r.returncode!=0
        else:
            assert r.returncode==0,(args[0],r.returncode)
            return json.loads(r.stdout)
    def operation(version,op,action="change"):
        return dict(action=action,project=version["project"],revision=version["revision"],operation=op)
    def project_call(bin,name,op=None,failed=False):
        return call(bin,name,*(["--stdin"] if op else []),"--workspace",project,op=op,failed=failed)
    call(old,"init")
    task=call(old,"task","new","--workspace",project,"--profile","melissa.code.implementer","--goal","Aralık kaydını incele")
    base=project_call(old,"agents")
    book=project_call(old,"agents",operation(base,dict(kind="create",name="İnceleme",runs=4,search=True,output_tokens=0)))
    first=book["agents"][0]
    def verify(bin,expected):
        shown=call(bin,"task","show",task["task_id"])
        assert all(shown[k]==task[k] for k in ["task_id","source_digest","goal","state","version"])
        state=project_call(bin,"agents")
        assert state["agents"]==expected["agents"] and state["jobs"]==expected["jobs"]
        assert state["revision"]==expected["revision"]
        assert digest(file)==original
        return state
    verify(new,book)
    empty=project_call(new,"library")
    docs=project_call(new,"library",operation(empty,dict(kind="import",title="Notlar",version="1.0",html=False,
        text="Proje takvimi\n\nPazartesi yedekleme alınır."),"use"))
    def search():
        found=project_call(new,"library",operation(docs,dict(kind="search",query="backup"),"use"))
        assert found["network_calls"]==0 and found["hits"][0]["line"]==3
        return found["hits"][0]
    hit=search()
    sources=list((home/"projects").rglob("library/*.enc"))
    assert len(sources)==2
    before={p:digest(p) for p in sources}
    rollback=verify(old,book)
    previous=project_call(old,"library")
    assert previous["sources"]==docs["sources"] and previous["revision"]==docs["revision"]
    assert "answer_model" not in previous and "answer_model" in docs
    found=project_call(old,"library",operation(previous,dict(kind="search",query="backup"),"use"))
    assert found["hits"][0]==hit
    project_call(old,"library",operation(previous,dict(kind="answer",request={}),"use"),failed=True)
    run=operation(rollback,dict(kind="run",agent=first["id"],query="Aralık",delay_seconds=0))
    changed=project_call(old,"agents",run)
    assert len(changed["jobs"])==1 and changed["jobs"][0]["status"]=="completed"
    assert changed["agents"][0]["remaining"]==3
    project_call(new,"agents",run,failed=True)
    verify(new,changed)
    assert before=={p:digest(p) for p in sources}
    assert hit==search()
    assert digest(file)==original
    print(json.dumps(dict(status="PASS",old_sha256=digest(old),new_sha256=digest(new),
        sequence=["old","new","old","new"],same_home=True,same_workspace=True,
        both_read_library=True,unknown_command_refused=True,task_preserved=True,agent_preserved=True,
        encrypted_library_bytes_preserved=True,project_unchanged=True,stale_run_rejected=True,
        jobs=1,remaining_runs=3,model_calls=0),indent=2))
