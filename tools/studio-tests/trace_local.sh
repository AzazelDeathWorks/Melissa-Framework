#!/bin/sh
# Optional Linux test. No payloads or request URLs are printed or retained.
set -eu
: "${MELISSA_BIN:?Provide MELISSA_BIN}"
case "${1:-model}" in
  library) export STUDIO_TRACE_LIBRARY=1 ;;
  model) unset STUDIO_TRACE_LIBRARY
         : "${LOCAL_GGUF:?Provide LOCAL_GGUF}"
         : "${LLAMA_SERVER:?Provide LLAMA_SERVER}" ;;
  *) exit 2 ;;
esac
unset STUDIO_AGENT_BROWSER
python3 -B - <<'PY'
import collections
import ipaddress
import json
import os
import pathlib
import re
import subprocess
import tempfile

with tempfile.TemporaryDirectory() as d:
    trace=pathlib.Path(d)/"connections"
    library="STUDIO_TRACE_LIBRARY" in os.environ
    script="library_quality.py" if library else "local_model.py"
    raw=subprocess.check_output(["strace","-f","-qq","-e","trace=connect,sendto,sendmsg,sendmmsg",
        "-s","0","-o",trace,"python3","-B","tools/studio-tests/"+script],timeout=155)
    report=json.loads(raw)
    destinations=[line for line in trace.read_text().splitlines() if "AF_INET" in line]
    addresses=[re.search(r'(?:inet_addr\("|inet_pton\(AF_INET6, ")([^"]+)"',line) for line in destinations]
    assert addresses and all(addresses)
    counts=collections.Counter(a[1] for a in addresses)
    assert all(ipaddress.ip_address(a).is_loopback for a in counts), "unexpected network address"
    print(json.dumps(dict(method="strace -f connect/sendto/sendmsg/sendmmsg -s 0",
        processes="library benchmark and Melissa service" if library else "temporary test, local model server, Melissa CLI and GUI service, no browser",
        binary_sha256=report["binary_sha256"],weights_sha256=report.get("weights_sha256"),
        expected_code_present=report.get("expected_code_present"),corpus_sha256=report.get("corpus_sha256"),
        observed_addresses=counts,only_loopback=True),indent=2))
PY
