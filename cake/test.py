"""Run with a fresh private data directory and only the bundled demo."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

cli = Path(sys.argv[1]).resolve()
demo = Path(__file__).with_name("demo.json")
sample = json.loads(demo.read_text())


def run(*args, code=0, stdin=None):
    result = subprocess.run([cli, *args], env=env, capture_output=True, text=True,
                            input=stdin, timeout=8)
    assert result.returncode == code, (args, result)
    return result.stdout


def rpc(name, **args):
    request = dict(jsonrpc="2.0", id=1, method="tools/call",
                   params=dict(name=name, arguments=args))
    return json.loads(run("mcp", stdin=json.dumps(request)+"\n"))["result"]


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    env = dict(os.environ, XDG_DATA_HOME=temp)
    assert json.loads(run("list")) == []
    recipe = root/"recipe.json"
    for change in [dict(id="../bad"), dict(id="-x"), dict(version=2),
                   dict(command="false"), dict(resources=["/"]), dict(seconds=61),
                   dict(backend="native"), dict(exit=-1), dict(id="a\n")]:
        recipe.write_text(json.dumps(sample | change))
        run("preview", recipe, code=1)
        assert rpc("validate", recipe=recipe.read_text())["isError"]
    run("preview", demo)
    run("import", demo, code=1)
    assert not (root/"cake-launcher").exists()
    run("import", demo, "--approve")
    run("import", demo, "--approve", code=1)
    assert json.loads(run("list")) == ["sample"]
    run("run", "sample", code=1)
    for action in ("build", "launch", "stop"):
        assert rpc(action, id="sample")["isError"]
    run("grant", "build", "sample")
    assert not rpc("build", id="sample")["isError"]
    assert rpc("build", id="sample")["isError"]
    run("build", "sample")
    run("grant", "launch", "sample")
    assert rpc("launch", id="sample", path="/")["isError"]
    assert not rpc("launch", id="sample")["isError"]
    assert json.loads(run("status", "sample"))["running"]
    run("run", "sample", code=1)
    run("grant", "stop", "sample")
    assert not rpc("stop", id="sample")["isError"]
    for _ in range(60):
        state = json.loads(run("status", "sample"))
        if not state["running"]:
            break
        time.sleep(.025)
    assert state["last_exit"] == "137"
    recipe.write_text(json.dumps(sample | dict(id="two", seconds=0, exit=7)))
    run("import", recipe, "--approve")
    run("build", "two")
    assert "Cake demo ready" in run("run", "two", code=7)
    for name in ["two","sample"]:
        assert (root/"cake-launcher"/name/"saves/demo.txt").read_text()=="Cake Launcher\n"
    selected = root/"selected demo"
    shutil.copy(cli.with_name("cake-demo"), selected)
    recipe.write_text(json.dumps(sample | dict(id="chosen",backend="native",seconds=0)))
    run("import", recipe, "--approve", selected)
    run("build","chosen")
    run("run","chosen")
    selected.write_bytes(b"changed")
    run("run","chosen",code=1)
    url="https://github.com/example/demo/blob/"+"a"*40+"/demo.rs"
    src=demo.with_suffix(".rs")
    pin=hashlib.sha256(src.read_bytes()).hexdigest()
    run("source-preview",url,src,pin)
    run("source-preview",url,src,"0"*64,code=1)
    run("source-preview",url.replace("a"*40,"main"),src,pin,code=1)
    run("source-build",url,src,pin,code=1)
    assert "source" in json.loads(rpc("diagnostics")["content"][0]["text"])
    for backend in ("lutris", "steam"):
        data = dict(version=1, id=backend, backend=backend, resources=["saves"])
        recipe.write_text(json.dumps(data | dict(target="42")))
        run("preview", recipe, code=1)
        recipe.write_text(json.dumps(data))
        for invalid in ("0", "-3", "1/2", "42 ", "steam://run/1"):
            run("import", recipe, "--approve", invalid, code=1)
        state = json.loads(run("import", recipe, "--approve", "42"))
        assert state["running"] is None and not state["can_stop"]
        assert state["entry"] == "42" and state["last_handoff"] is None
        assert json.loads(rpc("status", id=backend)["content"][0]["text"]) == state
        run("grant", "stop", backend, code=1)
        run("stop", backend, code=1)
        assert rpc("launch", id=backend)["isError"]
        if not Path("/.flatpak-info").exists():
            assert state["blocked"]
            run("build", backend, code=1)
    print("PASS external selections, denied stops and MCP status")
    print("PASS validation, fresh catalog, persistence, isolation, grants, launch, stop, exit, file pin and source preview")
