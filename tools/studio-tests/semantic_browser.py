"""Real optional model and GUI in a private, temporary project."""
import json
import subprocess
from pathlib import Path
from semantic_fixture import studio
from semantic_quality import model

with model() as (port,proc,report),studio() as app:
    app.add("Data protection","Lost files can be recovered from the latest snapshot in the recovery panel.\n\nConfigure the default video playback speed under preferences.","v1.2")
    app.add("Özel notlar","PRIVATE")
    app.consent(True)
    config={"port":port,"model":report["format"],"url":f"http://127.0.0.1:{app.port}/#token={app.token}"}
    answer=subprocess.check_output(["node",Path(__file__).with_name("semantic.cjs")],
        input=json.dumps(config),text=True,timeout=120)
    report["browser"]=json.loads(answer)
    print(json.dumps(report,indent=2))
