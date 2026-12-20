from pathlib import Path
import subprocess,json,os,tempfile,hashlib
exe=Path(os.environ['MELISSA_BIN'])
server=os.environ['LLAMA_SERVER']
weights=os.environ['LOCAL_GGUF']
with tempfile.TemporaryDirectory() as d:
    src=Path(d).resolve()
    fake=src/'fake.gguf'
    fake.write_bytes(b'Not weights')
    opts={'--alias':'model','--model':weights,'--kind':'chat','--server':server,
          '--idle-seconds':'3','--context':'512','--port':'18080'}
    cases=[('--host','192.0.2.1'),('--port','0'),('--port','65536'),('--port','22'),
           ('--alias','--help'),('--alias','A B'),('--alias','A/B'),('--context','111'),
           ('--idle-seconds','0'),('--idle-seconds','3601'),('--model',str(fake)),
           ('--server',str(fake)),('--server','llama-server'),('--kind','auto'),('--api-key','test-value')]
    for name,value in cases:
        params={**opts,name:value}
        test=subprocess.run([exe,'local-server',*(x for pair in params.items() for x in pair)],
            timeout=4,cwd=src,capture_output=True,text=True)
        assert test.returncode==2 and 'test-value' not in test.stderr, (name,test.returncode)
    assert list(src.iterdir())==[fake]
    print(json.dumps(dict(negative_cases=len(cases),no_server_started=True,no_files_created=True,
                          binary_sha256=hashlib.sha256(exe.read_bytes()).hexdigest()),indent=2))
