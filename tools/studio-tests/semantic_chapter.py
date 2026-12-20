"""Explicitly opt in to fetching the Rust installation guide. All queries
are asked against this local copy. No query is sent to the website."""
import json
import os
from semantic_fixture import studio
from semantic_quality import model
from rust_chapter_cases import samples

if os.environ.get("STUDIO_FETCH_RUST_BOOK")!="1":
    raise SystemExit("Set STUDIO_FETCH_RUST_BOOK=1 for the online import")
with studio() as app:
    url="https://doc.rust-lang.org/book/ch01-01-installation.html"
    app.view=app.use(dict(kind="fetch",title="The Rust Book",url=url,allow_once=True,version="stable"))
    source=app.view["sources"][0]
    app.consent(True)
    with model() as (port,proc,report):
        name=report["format"]
        opts=dict(port=port,model=name,format=name,sources=[source["id"]],allow_local=True,
                  min_similarity_milli=300 if name=="qwen3" else 500)
        rows=[]
        for question,anchor in samples:
            row=dict(query=question,target=anchor)
            for kind in ("search","hybrid"):
                result=app.use(dict(kind=kind,query=question,**(dict(embedding=opts) if kind=="hybrid" else {})))
                row[kind]=None
                for i,h in enumerate(result["hits"],1):
                    if anchor.lower() not in h["excerpt"].lower():
                        continue
                    proof=app.use(dict(kind="open",id=h["id"],digest=h["digest"],offset=h["offset"]))
                    assert proof["text"].startswith(h["excerpt"]) and proof["line"]==h["line"]
                    row[kind]=dict(rank=i,line=h["line"])
                    break
            rows.append(row)
        report.update(url=url,source_digest=source["digest"],probes=rows,
                      lexical_hits=sum(bool(r["search"]) for r in rows),
                      hybrid_hits=sum(bool(r["hybrid"]) for r in rows))
        print(json.dumps(report,indent=2,ensure_ascii=False))
