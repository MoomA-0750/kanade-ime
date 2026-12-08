#!/usr/bin/env python3
"""claude-lab の試験用 Windows VM（clab-win）の画面を操作する小さな道具（MCP の登録なしで使う。開発用）。
先に device-lease acquire clab-win と claude-lab win reset --start。終わったら claude-lab win stop。
usage: cu.py list | cu.py <tool> '<json args>' [<tool> '<json>' ...] ('sleep' '<秒>' も可、'shot' '<出力.png>[,x,y,w,h]')
"""
import base64, io, json, re, subprocess, sys, time, urllib.request

_status = subprocess.run(["claude-lab", "win", "status"], capture_output=True, text=True, check=True).stdout
URL = f"http://{re.search(r'ip=([0-9.]+)', _status).group(1)}:8000/mcp"
SID = None


def rpc(method, params=None, notify=False):
    global SID
    body = {"jsonrpc": "2.0", "method": method}
    if not notify:
        body["id"] = 1
    if params is not None:
        body["params"] = params
    headers = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
    if SID:
        headers["Mcp-Session-Id"] = SID
    req = urllib.request.Request(URL, json.dumps(body).encode(), headers)
    with urllib.request.urlopen(req, timeout=90) as r:
        SID = r.headers.get("Mcp-Session-Id") or SID
        if notify:
            return None
        if "event-stream" in r.headers.get("Content-Type", ""):
            for line in r:
                if line.startswith(b"data:"):
                    msg = json.loads(line[5:])
                    if msg.get("id") == 1:
                        return msg
        return json.loads(r.read())


def call(name, args):
    return rpc("tools/call", {"name": name, "arguments": args})


def main(argv):
    rpc("initialize", {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "cu", "version": "1"}})
    rpc("notifications/initialized", notify=True)
    if argv == ["list"]:
        for t in rpc("tools/list")["result"]["tools"]:
            print(t["name"], list(t.get("inputSchema", {}).get("properties", {})))
        return
    for name, arg in zip(argv[::2], argv[1::2]):
        if name == "sleep":
            time.sleep(float(arg))
        elif name == "shot":
            # 撮って切り抜き、横 1100px までに縮める
            from PIL import Image
            path, *box = arg.split(",")
            res = call("computer_screenshot", {})["result"]
            data = next(c["data"] for c in res["content"] if c["type"] == "image")
            im = Image.open(io.BytesIO(base64.b64decode(data)))
            print("screen", im.size)
            if box:
                x, y, w, h = map(int, box)
                im = im.crop((x, y, x + w, y + h))
            if im.width > 1100:
                im = im.resize((1100, im.height * 1100 // im.width))
            im.save(path)
        else:
            res = call(name, json.loads(arg))
            r = res.get("result", res)
            out = " ".join(c.get("text", "") for c in r.get("content", [])) if "content" in r else json.dumps(r)
            print(name, out[:600])


main(sys.argv[1:])
