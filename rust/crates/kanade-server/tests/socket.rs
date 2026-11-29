//! ソケットの層の試験（偽の辞書の host を本物の AF_UNIX のソケットでつなぐ）

use kanade_dict::EmojiShortcodes;
use kanade_engine::{Engine, EngineSettings, FakeSource};
use kanade_host::Host;
use kanade_server::socket::{is_alive, SocketServer, UnixStream};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Env {
    dir: PathBuf,
    path: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
    host: Arc<Host>,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn env(tag: &str) -> Env {
    let dir = std::env::temp_dir().join(format!("kanade-sock-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(EngineSettings::default(), Some(Arc::new(FakeSource::new(false))), EmojiShortcodes::default_table());
    Env { path: dir.join("e.sock"), dir, log: Arc::default(), host: Arc::new(Host::new(engine)) }
}

fn server(e: &Env) -> SocketServer {
    let log = e.log.clone();
    SocketServer::new(e.path.clone(), e.host.clone(), Arc::new(move |s| log.lock().unwrap().push(s.to_string())))
}

fn read_until(s: &mut UnixStream, want: impl Fn(&str) -> bool, secs: u64) -> String {
    s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_secs(secs);
    let mut buf = [0u8; 4096];
    while Instant::now() < until {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(_) => {}
        }
        if want(&String::from_utf8_lossy(&got)) {
            break;
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

fn wait_log(e: &Env, needle: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if e.log.lock().unwrap().iter().any(|l| l.contains(needle)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn hello_over_socket_with_cr_and_unterminated_last_line() {
    let e = env("hello");
    let sv = server(&e);
    assert!(sv.start().unwrap());
    let mut a = UnixStream::connect(&e.path).unwrap();
    // 区切りは \r・\r\n・\n、終わりに区切りの無い最後の行も処理する（Java の readLine）
    a.write_all(b"hello\t1\t1\tfake\r").unwrap();
    let first = read_until(&mut a, |s| s.contains('\n'), 3);
    assert!(first.ends_with('\n') && !first.is_empty(), "hello の返事が来ない: {first:?}");
    a.write_all(b"\r\nhello\t1\t1\tfake\nhello\t1\t1\tfake").unwrap();
    a.shutdown(std::net::Shutdown::Write).unwrap();
    let rest = read_until(&mut a, |_| false, 1);
    assert_eq!(rest.matches('\n').count(), 4, "残りの hello 2 つの返事（各 2 行）: {rest:?}");
    assert!(wait_log(&e, "client 1 closed"));
}

#[test]
fn second_server_refused_and_stale_socket_replaced() {
    let e = env("alive");
    let sv = server(&e);
    assert!(sv.start().unwrap());
    assert!(is_alive(&e.path));
    assert!(!server(&e).start().unwrap(), "動いているエンジンがあれば false");
    // 古いソケットのファイル（待っている者がいない）は消して作り直す
    let e2 = env("stale");
    drop(std::os::unix::net::UnixListener::bind(&e2.path).unwrap());
    assert!(e2.path.exists() && !is_alive(&e2.path));
    assert!(server(&e2).start().unwrap());
    assert!(is_alive(&e2.path));
}

#[test]
fn two_clients_get_distinct_ids_and_disconnect_is_seen() {
    let e = env("ids");
    assert!(server(&e).start().unwrap());
    let mut a = UnixStream::connect(&e.path).unwrap();
    let mut b = UnixStream::connect(&e.path).unwrap();
    a.write_all(b"hello\t1\t1\tfake\n").unwrap();
    b.write_all(b"hello\t1\t1\tfake\n").unwrap();
    read_until(&mut a, |s| s.contains('\n'), 3);
    read_until(&mut b, |s| s.contains('\n'), 3);
    drop(a);
    drop(b);
    assert!(wait_log(&e, "client 1 closed") && wait_log(&e, "client 2 closed"));
    assert!(wait_log(&e, "client 2 connected"));
}

#[test]
fn client_that_never_reads_is_cut_without_blocking_others() {
    let e = env("slow");
    assert!(server(&e).start().unwrap());
    let slow = UnixStream::connect(&e.path).unwrap();
    // 読まないつなぎに返事を溜めさせる。待ち行列があふれたら切られ、host の錠は止まらない
    let mut w = slow.try_clone().unwrap();
    let writer = std::thread::spawn(move || {
        for _ in 0..200_000 {
            if w.write_all(b"hello\t1\t1\tfake\n").is_err() {
                break;
            }
        }
    });
    assert!(wait_log(&e, "あふれた"), "待ち行列があふれてつなぎを切る: {:?}", e.log.lock().unwrap());
    let mut ok = UnixStream::connect(&e.path).unwrap();
    ok.write_all(b"hello\t1\t1\tfake\n").unwrap();
    assert!(read_until(&mut ok, |s| s.contains('\n'), 3).contains('\n'), "ほかのつなぎは動く");
    drop(slow);
    let _ = writer.join();
}
