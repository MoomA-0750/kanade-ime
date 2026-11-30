#!/usr/bin/env python3
"""Kotlin 版と Rust 版のエンジン（kanade-engine serve）を同じ操作で測る（フェーズ 3a 手順 6）。

起動から最初のキーの返事まで・常駐メモリ（RSS）・1 キーあたりの CPU 時間。
使い方: scripts/bench-engine.py kotlin|rust [--zenz on|off] [--runs N] [--latency]
--latency: 起動から zenz の並べ替えが届くまで・打ち終えてから（最後のキーの done から）予測・並べ替えが届き終えるまで
前提: リポジトリの直下で実行。Kotlin は desktop/build/install、Rust は rust/target/release/kanade-engine。
設定・状態は使い捨てのフォルダに閉じ込める（普段の設定に触らない）。
"""
import argparse, json, os, shutil, socket, subprocess, sys, tempfile, threading, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DATA = os.path.join(ROOT, "app/build/generated/kanadeAssets")
JDK = os.path.expanduser("~/.local/opt/jdk-21.0.12.1+1")
ZENZ_LIB = os.path.join(ROOT, ".cache/host-zenz")
TICK = os.sysconf("SC_CLK_TCK")

# 打つ文（ローマ字）。変換して確定する
PHRASES = ["kyouhatenkigaiidesune", "watashiwagakkouniikimasu", "arigatougozaimasu",
           "kinounoyorugohanwotabemashita", "kaigiwashichijikaraharimasu"]


def cpu_s(pid):
    """プロセス全体（全スレッド）の user+sys 秒"""
    with open(f"/proc/{pid}/stat") as f:
        p = f.read().rsplit(")", 1)[1].split()
    return (int(p[11]) + int(p[12])) / TICK


def rss_mb(pid):
    with open(f"/proc/{pid}/status") as f:
        for l in f:
            if l.startswith("VmRSS:"):
                return int(l.split()[1]) / 1024


def child_pid(proc):
    """Kotlin は起動スクリプトが java を exec するので pid はそのまま"""
    return proc.pid


class Conn:
    def __init__(self, path, deadline):
        while True:
            try:
                s = socket.socket(socket.AF_UNIX)
                s.connect(path)
                break
            except OSError:
                s.close()
                if time.time() > deadline:
                    raise SystemExit("つながらなかった")
                time.sleep(0.002)
        self.s = s
        self.lines = []
        self.cv = threading.Condition()
        threading.Thread(target=self._read, daemon=True).start()
        self.n = 0

    def _read(self):
        buf = b""
        while True:
            d = self.s.recv(65536)
            if not d:
                break
            buf += d
            while b"\n" in buf:
                l, buf = buf.split(b"\n", 1)
                with self.cv:
                    self.lines.append((time.perf_counter(), l.decode("utf-8", "replace")))
                    self.cv.notify_all()

    def send(self, *f):
        self.s.sendall(("\t".join(f) + "\n").encode())

    def key(self, ch, vk=None, mods=0, wait=5.0):
        """キー（押す・離す）を送り、押したほうの done を待つ。戻りは done までの秒"""
        vk = vk if vk is not None else ord(ch.upper())
        c = ord(ch)
        self.n += 1
        i = self.n
        t0 = time.perf_counter()
        self.send("key", str(i), "d", str(vk), str(c), str(mods), "0")
        self._wait(f"done\t{i}\t", wait)
        t1 = time.perf_counter()
        self.n += 1
        self.send("key", str(self.n), "u", str(vk), "0", str(mods), "0")
        self._wait(f"done\t{self.n}\t", wait)
        return t1 - t0

    def _wait(self, prefix, timeout):
        end = time.time() + timeout
        with self.cv:
            while not any(l.startswith(prefix) for _, l in self.lines):
                r = end - time.time()
                if r <= 0:
                    raise SystemExit(f"返事なし: {prefix!r}")
                self.cv.wait(r)


def start(kind, zenz, tmp):
    env = dict(os.environ)
    for k in ("XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
        d = os.path.join(tmp, k)
        os.makedirs(d, exist_ok=True)
        env[k] = d
    sock = os.path.join(tmp, "e.sock")
    if kind == "rust":
        cmd = [os.path.join(ROOT, "rust/target/release/kanade-engine"), "serve", "--socket", sock]
        env["KANADE_DATA"] = DATA
        env["KANADE_ZENZ_LIB"] = os.path.join(ZENZ_LIB, "libkanade_zenz.so") if zenz else "/nonexistent"
    else:
        cmd = [os.path.join(ROOT, "desktop/build/install/kanade-engine/bin/kanade-engine"),
               "--data", DATA, "--socket", sock, "serve"]
        env["JAVA_HOME"] = JDK
        env["JAVA_OPTS"] = f"-Dkanade.native={ZENZ_LIB if zenz else '/nonexistent'}"
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, env=env, cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return p, sock, t0


def run(kind, zenz):
    tmp = tempfile.mkdtemp(prefix="kbench")
    try:
        p, sock, t0 = start(kind, zenz, tmp)
        c = Conn(sock, time.time() + 60)
        t_conn = time.perf_counter() - t0
        c.send("hello", "1", str(os.getpid()), "fcitx5")
        c.send("focus", "1")
        c.send("field", "normal", "", "")
        c._wait("c\t0\tmode", 20)
        mode = [l for _, l in c.lines if l.startswith("c\t0\tmode")][0]
        if mode.endswith("\t0"):  # 日本語オフなら Ctrl+Space で入れる
            c.key(" ", vk=32, mods=2)
        dt = c.key("k")
        t_first = time.perf_counter() - t0
        pid = child_pid(p)
        time.sleep(1.0)
        rss0, cpu_start = rss_mb(pid), cpu_s(pid)
        # 静かな時の CPU（見張り・JIT の残りなど）を 3 秒測る
        time.sleep(0.5)
        a = cpu_s(pid); time.sleep(3.0); idle = (cpu_s(pid) - a) / 3.0
        # 打つ: 1 文ごとに ローマ字 → Space（変換）→ Enter（確定）。1 文字ごとに 70ms あける
        c.key("\x08", vk=8)
        keys = 0
        lat = []
        cpu_a, w_a = cpu_s(pid), time.perf_counter()
        for ph in PHRASES:
            for ch in ph:
                lat.append(c.key(ch)); keys += 1
                time.sleep(0.07)
            lat.append(c.key(" ", vk=32)); keys += 1
            time.sleep(0.4)
            lat.append(c.key("\r", vk=13)); keys += 1
            time.sleep(0.2)
        time.sleep(2.0)  # 並べ替え・予測が終わるのを待つ
        cpu_b, w_b = cpu_s(pid), time.perf_counter()
        rss1 = rss_mb(pid)
        net = (cpu_b - cpu_a) - idle * (w_b - w_a)
        lat.sort()
        r = {
            "kind": kind, "zenz": zenz,
            "commits": sum(1 for _, l in c.lines if l.split("\t")[:3][-1:] == ["commit"] or "\tcommit\t" in l),
            "connect_ms": round(t_conn * 1000), "first_key_done_ms": round(t_first * 1000),
            "first_key_reply_ms": round(dt * 1000, 1),
            "startup_cpu_s": round(cpu_start, 2),
            "rss_after_start_mb": round(rss0), "rss_after_typing_mb": round(rss1),
            "keys": keys, "idle_cpu_s_per_s": round(idle, 3),
            "cpu_ms_per_key": round(net / keys * 1000, 1),
            "key_reply_median_ms": round(lat[len(lat) // 2] * 1000, 2),
            "key_reply_p95_ms": round(lat[int(len(lat) * 0.95)] * 1000, 2),
        }
        p.terminate()
        try:
            p.wait(10)
        except subprocess.TimeoutExpired:
            p.kill()
        return r
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def id0_after(c, t, until):
    """時刻 t より後に届いた id 0 の命令（並べ替え・予測の結果）の時刻の列。until 秒まで待つ"""
    time.sleep(until)
    with c.cv:
        return [tt for tt, l in c.lines if tt > t and l.startswith("c\t0\t") and l.split("\t")[2] in ("compose", "cands")]


def run_latency(kind, zenz):
    tmp = tempfile.mkdtemp(prefix="kbench")
    try:
        p, sock, t0 = start(kind, zenz, tmp)
        c = Conn(sock, time.time() + 60)
        c.send("hello", "1", str(os.getpid()), "fcitx5")
        c.send("focus", "1")
        c.send("field", "normal", "", "")
        c._wait("c\t0\tmode", 20)
        mode = [l for _, l in c.lines if l.startswith("c\t0\tmode")][0]
        if mode.endswith("\t0"):
            c.key(" ", vk=32, mods=2)
        # 起動から: 読みを打ち、並べ替えの結果（id 0）が初めて届くまで。届かなければ 1 秒ごとに 1 文字消して打ち直す
        first = None
        deadline = time.perf_counter() + 60
        for ch in "kyou":
            c.key(ch)
        while first is None and time.perf_counter() < deadline:
            got = id0_after(c, t0, 0.2)
            if got:
                first = got[0]
                break
            if time.perf_counter() - t0 > 1 and int((time.perf_counter() - t0) * 5) % 5 == 0:
                c.key("\x08", vk=8)
                c.key("u")
        zenz_ready = None if first is None else round((first - t0) * 1000)
        c.key("\x1b", vk=27)
        time.sleep(1.0)
        # 打ち終えてから: 1 文を 70ms ごとに打ち、最後のキーの done から、id 0 の命令が届き終えるまで（5 秒見る）
        tails, firsts = [], []
        for ph in PHRASES:
            for ch in ph:
                c.key(ch)
                time.sleep(0.07)
            t_end = time.perf_counter()
            got = id0_after(c, t_end, 5.0)
            if got:
                firsts.append(got[0] - t_end)
                tails.append(got[-1] - t_end)
            c.key("\x1b", vk=27)
            time.sleep(0.3)
        med = lambda v: None if not v else round(sorted(v)[len(v) // 2] * 1000)
        r = {"kind": kind, "zenz": zenz, "zenz_ready_ms": zenz_ready, "phrases": len(PHRASES), "answered": len(tails),
             "after_typing_first_ms_median": med(firsts), "after_typing_last_ms_median": med(tails),
             "after_typing_last_ms_max": None if not tails else round(max(tails) * 1000)}
        p.terminate()
        try:
            p.wait(10)
        except subprocess.TimeoutExpired:
            p.kill()
        return r
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("kind", choices=["kotlin", "rust"])
    ap.add_argument("--zenz", choices=["on", "off"], default="on")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--latency", action="store_true")
    a = ap.parse_args()
    f = run_latency if a.latency else run
    for _ in range(a.runs):
        print(json.dumps(f(a.kind, a.zenz == "on"), ensure_ascii=False), flush=True)
