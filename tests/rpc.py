"""External SDK test driver only. Never invokes a real wake request with a valid target."""
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

def frame(method, params):
    raw = json.dumps(dict(method=method, params=params), ensure_ascii=False).encode()
    return struct.pack("<I",len(raw))+raw

check = {"action":"check-settings","step":"","value":""}
example = "тест = 02:00:00:00:00:01"
calls = [
    ("init", {"api":1, "info":{}, "settings":{}}),
    ("panel.action", check),
    ("configure", {"pcs":"тест = bad", "armed":True}),
    ("panel.action", check),
    ("command","включи компьютер"),
    ("configure", {"pcs":example, "armed":False}),
    ("panel.action", check),
    ("command","включи компьютер"),
    ("tool", {"name":"wake_pc_wol", "arguments":{}}),
    ("configure", {"pcs":example, "armed":True}),
    ("panel.action", check),
    ("command","не включай компьютер"),
    ("tool", {"name":"wake_pc_wol", "arguments":{"pc":"чужой"}}),
    ("configure", {"armed":False}),
    ("shutdown",{}),
]
trial = Path(sys.argv[-1]).name == "wake-pc-test"
if trial:
    calls[11] = ("command", "включи компьютер")
with tempfile.TemporaryDirectory() as work:
    args = [str(Path(a).resolve()) for a in sys.argv[1:]]
    p = subprocess.run(args, input=b"".join(frame(*r) for r in calls), cwd=work, env={},
                       capture_output=True, check=True, timeout=15)
    assert not list(Path(work).iterdir())
assert b"02:00" not in p.stderr and b"UDP" not in p.stderr
data = p.stdout
replies = []
for _ in calls[:-1]:
    size, = struct.unpack_from("<I",data)
    replies.append(json.loads(data[4:4+size]))
    data = data[4+size:]
assert data == b""
assert replies[0]["result"]["api"] == 1
if trial:
    assert not replies[0]["result"]["tools"]
else:
    tool, = replies[0]["result"]["tools"]
    assert tool["type"]=="function" and tool["name"]=="wake_pc_wol" and "pc" in tool["parameters"]["properties"]
for i, word in [(1,"пуст"),(3,"MAC"),(6,"выключена"),(10,"разрешена")]:
    assert word in replies[i]["result"]["message"]
for i in [2,4,5,7,9,11,13]:
    assert replies[i] == {"result":None}
if trial:
    assert all("Неизвестный инструмент" in replies[n]["error"] for n in (8,12))
else:
    assert "отключено" in replies[8]["error"]
    assert "не найден" in replies[12]["error"]
print(Path(sys.argv[-1]).name, "PASS: 15 SDK frames, init, tool schema, panel validation, configure, refusals, shutdown")
