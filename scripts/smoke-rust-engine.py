#!/usr/bin/env python3
"""配布物の Rust 版エンジンを、入れずに使い捨てのホームで動かして確かめる（macOS・Linux）。

使い方: scripts/smoke-rust-engine.py <配布物の engine フォルダ（bin・native・data がある）>
確かめること: 起動 → 変換して確定 → zenz が読める → 2 つ目は起きない → 強制終了の残りがあっても再起動できる → 終了。
設定・学習・ソケット・展開した辞書は使い捨てのホームに閉じ込める（入っている Kanade に触れない）。
"""
import importlib.util, os, shutil, signal, socket, subprocess, sys, tempfile, time

spec = importlib.util.spec_from_file_location("bench", os.path.join(os.path.dirname(os.path.abspath(__file__)), "bench-engine.py"))
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)


def main(src):
    # Unix ソケットの長さの上限（macOS は 104 バイト）があるので、短い場所に置く
    tmp = tempfile.mkdtemp(prefix="ks", dir="/tmp")
    procs = []
    try:
        engine = os.path.join(tmp, "engine")
        shutil.copytree(src, engine, symlinks=True)
        exe = os.path.join(engine, "bin", "kanade-engine")
        sock = os.path.join(tmp, "e.sock")
        env = {k: v for k, v in os.environ.items() if not k.startswith(("XDG_", "KANADE_"))}
        env["HOME"] = tmp
        args = ["--data", os.path.join(engine, "data"), "--socket", sock]

        def serve():
            p = subprocess.Popen([exe, "serve", *args], env=env, cwd=tmp, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            procs.append(p)
            return p

        def type_phrase():
            c = bench.open_client(sock)
            for ch in "kyouhatenkigaiidesune":
                c.key(ch)
            c.key(" ", vk=32)
            c.key("\r", vk=13)
            commits = [l.split("\t", 3)[3] for _, l in c.lines if "\tcommit\t" in l]
            assert commits, "確定の命令が来ない"
            time.sleep(2.0)
            c.s.shutdown(socket.SHUT_RDWR)  # 読みのスレッドを終わらせてから閉じる
            return commits[-1]

        p = serve()
        print("1 回目の確定:", type_phrase())
        second = serve()
        second.wait(15)
        print("2 つ目は起きない: 終了コード", second.returncode, "／1 つ目は生きている:", p.poll() is None)
        assert p.poll() is None
        p.send_signal(signal.SIGKILL)
        p.wait(10)
        print("強制終了の後にソケットが残っている:", os.path.exists(sock))
        p = serve()
        print("再起動の後の確定:", type_phrase())
        p.send_signal(signal.SIGTERM)
        p.wait(15)
        print("終了の知らせで終わる: 終了コード", p.returncode, "／ソケットが残る:", os.path.exists(sock))
        z = subprocess.run([exe, "zenz", "--data", os.path.join(engine, "data"), "きょうはいいてんき"], env=env, cwd=tmp, capture_output=True, text=True, timeout=120)
        print("zenz の命令: 終了コード", z.returncode, "\n" + z.stdout.strip()[:600] + z.stderr.strip()[-600:])
        for root, _, files in os.walk(tmp):
            if "engine.log" in files:
                with open(os.path.join(root, "engine.log"), encoding="utf-8") as f:
                    print("--- engine.log ---\n" + "".join(f.readlines()[-20:]).rstrip())
        assert z.returncode == 0
        print("SMOKE-OK")
    finally:
        for p in procs:
            if p.poll() is None:
                p.kill()
                p.wait()
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main(sys.argv[1])
