//! ソケットの層の試験（偽の辞書の host を本物の AF_UNIX のソケットでつなぐ）。
//! Windows でも走る（kanade_server::socket の UnixListener・UnixStream は Windows では uds_windows）。
//! 置き場のフォルダーの権限・uid の試験だけ unix 専用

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
    drop(kanade_server::socket::UnixListener::bind(&e2.path).unwrap());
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

#[test]
fn admin_only_on_admin_socket_when_configured() {
    let e = env("admin");
    e.host.set_on_admin(|c, a| (true, format!("did {c} {a}")));
    let admin = e.dir.join("admin.sock");
    assert!(server(&e).with_admin_socket(admin.clone()).start().unwrap());
    // ふだんの口（Windows では隔離されたアプリにも開く）からの admin は、パスを受け取らずに断る
    let mut a = UnixStream::connect(&e.path).unwrap();
    a.write_all(b"admin\t7\texport-android\t/x/y.json\n").unwrap();
    let got = read_until(&mut a, |s| s.contains('\n'), 3);
    assert_eq!(got, "admin\t7\t0\tこの口では受けられない\n");
    // admin の口からは受ける
    let mut b = UnixStream::connect(&admin).unwrap();
    b.write_all(b"admin\t8\texport-android\t/x/y.json\n").unwrap();
    let got = read_until(&mut b, |s| s.contains('\n'), 3);
    assert_eq!(got, "admin\t8\t1\tdid export-android /x/y.json\n");
}

#[test]
fn admin_on_main_socket_without_admin_socket() {
    let e = env("admin1");
    e.host.set_on_admin(|c, _| (true, c.to_string()));
    assert!(server(&e).start().unwrap());
    let mut a = UnixStream::connect(&e.path).unwrap();
    a.write_all(b"admin\t1\tclear-learning\t\n").unwrap();
    assert_eq!(read_until(&mut a, |s| s.contains('\n'), 3), "admin\t1\t1\tclear-learning\n");
}

#[cfg(unix)]
#[test]
fn socket_dir_must_be_private() {
    use std::os::unix::fs::PermissionsExt;
    // 無いフォルダーは 0700 で作り、ソケットは 0600
    let e = env("private");
    let sub = e.dir.join("run").join("kanade-1");
    let path = sub.join("engine.sock");
    let sv = SocketServer::new(path.clone(), e.host.clone(), Arc::new(|_| {}));
    assert!(sv.start().unwrap());
    assert_eq!(std::fs::metadata(&sub).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    // ほかの人が書けるフォルダー（共有の /tmp と同じ）には置かない
    let shared = e.dir.join("shared");
    std::fs::create_dir(&shared).unwrap();
    std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o1777)).unwrap();
    let sv = SocketServer::new(shared.join("e.sock"), e.host.clone(), Arc::new(|_| {}));
    let err = sv.start().unwrap_err();
    assert!(err.to_string().contains("ほかの人が書ける"), "{err}");
    assert!(!shared.join("e.sock").exists());
    // シンボリックリンクのフォルダーも断る
    let link = e.dir.join("link");
    std::os::unix::fs::symlink(&sub, &link).unwrap();
    let sv = SocketServer::new(link.join("e.sock"), e.host.clone(), Arc::new(|_| {}));
    assert!(sv.start().unwrap_err().to_string().contains("シンボリックリンク"));
}

#[cfg(unix)]
#[test]
fn default_path_without_xdg_runtime_dir_is_private() {
    use kanade_server::socket::runtime_socket_path;
    assert_eq!(runtime_socket_path(Some("/run/user/5".as_ref())), PathBuf::from("/run/user/5/kanade-engine.sock"));
    for none in [None, Some("".as_ref())] {
        let p = runtime_socket_path(none);
        let dir = p.parent().unwrap();
        assert_ne!(dir, std::env::temp_dir(), "共有の一時フォルダーに直接置かない: {}", p.display());
        // SAFETY: geteuid は引数を取らず、失敗しない
        let uid = unsafe { libc::geteuid() };
        assert_eq!(dir, std::env::temp_dir().join(format!("kanade-{uid}")));
    }
}
