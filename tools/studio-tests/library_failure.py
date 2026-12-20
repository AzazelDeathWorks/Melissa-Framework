"""Offline CLI failure checks. The missing certificate file stops client
construction. An unusable numeric loopback proxy is a second backstop."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

binary = Path(os.environ["MELISSA_BIN"]).resolve(strict=True)
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp).resolve()
    workspace = root / "project"
    workspace.mkdir()
    base = [str(binary), "--home", str(root / "state"), "--json"]
    subprocess.run(base + ["init"], stdout=subprocess.DEVNULL, check=True)
    env = dict(os.environ, SSL_CERT_FILE=str(root / "missing-ca.pem"),
               no_proxy="", NO_PROXY="", https_proxy="http://127.0.0.1:1",
               HTTPS_PROXY="http://127.0.0.1:1")
    def call(req=None, fail=False):
        result = subprocess.run(base + ["library", "--stdin", "--workspace", str(workspace)],
            input=json.dumps(req or {"action":"list"}, ensure_ascii=False), text=True,
            capture_output=True, timeout=10, env=env)
        if fail:
            assert result.returncode != 0
            return
        assert result.returncode == 0
        return json.loads(result.stdout)
    def request(**op):
        return dict(action="use", project=view["project"], revision=view["revision"], operation=op)
    url = "https://doc.rust-lang.org/book/ch01-01-installation.html"
    view = call()
    local = dict(kind="import", title="Stored copy", version="v1.0", html=False, url=url)
    for oversized in ("x" * (512*1024 + 1), "a\n\n" * 120001):
        call(request(**local, text=oversized), fail=True)
        assert call() == view
    print("ok - oversized body and excess passage count rejected before commitment")
    view = call(request(**local, text="Previous copy retained"))
    source = view["sources"][0]
    renewal = request(kind="fetch", url=url, title="Stored copy", version="v1.0",
                      allow_once=True, replace=source["id"])
    call(renewal, fail=True)
    after = call()
    assert after["revision"] == view["revision"] + 1
    assert after["sources"] == view["sources"]
    call(renewal, fail=True)
    assert call() == after
    view = after
    hit = call(request(kind="search", query="retained"))["hits"][0]
    assert hit["digest"] == source["digest"] and hit["excerpt"] == "Previous copy retained"
    print("ok - failed client setup consumes consent once, rejects replay and retains previous text")
