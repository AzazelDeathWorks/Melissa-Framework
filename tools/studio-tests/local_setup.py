"""Check the GUI profile helper in a fresh workspace. No server is started."""
import subprocess
from pathlib import Path
from semantic_fixture import studio

with studio() as app:
    url=f"http://127.0.0.1:{app.port}/#token={app.token}"
    result=subprocess.check_output(["node",Path(__file__).with_name("local_setup.cjs")],
                                    input=url,text=True,timeout=65)
    assert not app.post("library",dict(action="list"))["answer_model"]
    print(result.strip())
