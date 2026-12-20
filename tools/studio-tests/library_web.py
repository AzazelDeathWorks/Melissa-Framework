"""Explicitly opt in to GET robots.txt and a public chapter from The Rust Book.
This test twice authorizes a fetch (initial and conditional refresh)."""
from pathlib import Path
import json,os,subprocess,tempfile
if os.environ.get("STUDIO_FETCH_RUST_BOOK")!="1":
    raise SystemExit("Web access disabled. Set STUDIO_FETCH_RUST_BOOK=1 for this test.")
exe=Path(os.environ['MELISSA_BIN']).resolve(strict=True)
with tempfile.TemporaryDirectory() as temp:
    base=Path(temp)
    root=base/'project'
    root.mkdir()
    cmd=[str(exe),'--home',str(base/'state'),'--json']
    subprocess.check_output([*cmd,'init'])
    def call(op=None):
        req={'action':'use','project':v['project'],'revision':v['revision'],'operation':op} if op else {'action':'list'}
        result=subprocess.run([*cmd,'library','--stdin','--workspace',str(root)],text=True,input=json.dumps(req),capture_output=True,timeout=50)
        if result.returncode:
            print('failed',result.returncode,result.stdout[:180],result.stderr[:180])
            raise SystemExit(1)
        return json.loads(result.stdout)
    url='https://doc.rust-lang.org/book/ch01-01-installation.html'
    v=call()
    v=call(dict(kind='fetch',url=url,title='The Rust Book',version='stable',allow_once=True))
    assert len(v['sources'])==1
    original=v['sources'][0]
    v=call(dict(kind='fetch',url=url,title='The Rust Book',version='stable',allow_once=True,replace=original['id']))
    assert len(v['sources'])==1
    updated=v['sources'][0]
    assert updated['observed_ms']>=original['observed_ms']
    results=call(dict(kind='search',query='rustup'))
    hit=results['hits'][0]
    proof=call(dict(kind='open',id=hit['id'],digest=hit['digest'],offset=hit['offset']))
    assert 'rustup' in proof['text'].lower()
    # Hand-labelled after reading this chapter. Report misses too, and do
    # not treat these same-chapter checks as independent acceptance data.
    samples=[
        ("rustup güncelleme", "rustup update"),
        ("rustc sürüm", "rustc --version"),
        ("Windows kurulum", "Visual Studio"),
        ("yerel belgeler nasıl açılır", "rustup doc"),
        ("önbellek cargo", "--offline"),
        ("Ubuntu derleyici", "build-essential"),
        ("linker errors", "C compiler"),
        ("how to uninstall rustup", "rustup self uninstall"),
        ("what does xcode-select install", "xcode-select"),
        ("offline documentation", "rustup doc"),
        ("how to get dependencies in advance", "get-dependencies"),
        ("version commit hash", "commit date"),
    ]
    details=[]
    for query,anchor in samples:
        result=call(dict(kind="search",query=query))
        assert result["network_calls"]==result["model_calls"]==0
        position=None
        for n,item in enumerate(result["hits"],1):
            if anchor.lower() not in item["excerpt"].lower():
                continue
            cited=call(dict(kind="open",id=item["id"],digest=item["digest"],offset=item["offset"]))
            assert cited["line"]==item["line"] and cited["text"].startswith(item["excerpt"])
            position=n
            break
        details.append(dict(query=query,expected=anchor,rank=position))
    print(json.dumps(dict(status='PASS',url=url,unchanged_response=updated['id']==original['id'],
        source_digest=hit['digest'],line=hit['line'],source_bytes=v['bytes'],matches=len(results['hits']),
        search_network=results['network_calls'],probes=details,passages_found=sum(bool(d["rank"]) for d in details)),
        indent=2,ensure_ascii=False))
