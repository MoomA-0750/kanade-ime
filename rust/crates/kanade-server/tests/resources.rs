//! 壊れた辞書のファイル: 開くときに誤りになり（引いて panic しない）、展開したものが壊れていれば .kgz から展開し直し、
//! それでもだめなら語の無い候補で動ける（decisions.md 2026-12-01「壊れたモデル・辞書」）

use kanade_dict::system::{write_kdic, WordEntry};
use kanade_engine::{CandidateSource, DateCandidates};
use kanade_server::resources::Resources;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kanade-res-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("data")).unwrap();
    d
}

fn kcon(size: i32) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(&kanade_dict::connection::MAGIC.to_be_bytes());
    d.extend_from_slice(&size.to_be_bytes());
    d.resize(8 + 2 * (size * size) as usize, 0);
    d
}

fn kpos() -> Vec<u8> {
    kanade_dict::pos::PosTable::from_kinds(vec![0; 4]).write()
}

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

fn res(d: &std::path::Path) -> Resources {
    let mut r = Resources::new(d.join("data"));
    r.cache = d.join("cache");
    r
}

fn words() -> Vec<u8> {
    write_kdic(&[WordEntry::new("はし", 1, 1, 3000, "橋"), WordEntry::new("かな", 2, 2, 3000, "仮名")])
}

#[test]
fn broken_kdic_is_an_error_and_empty_source_works() {
    let d = dir("broken");
    let mut kdic = words();
    let n = kdic.len();
    kdic[24 + 4..24 + 8].copy_from_slice(&9999i32.to_be_bytes()); // 読みの位置を壊す
    fs::write(d.join("data/system.kdic"), &kdic[..n]).unwrap();
    fs::write(d.join("data/connection.kcon"), kcon(4)).unwrap();
    fs::write(d.join("data/pos.kpos"), kpos()).unwrap();
    let r = res(&d);
    let e = r.dict_source_with(DateCandidates::new(None)).err().expect("壊れた辞書は誤り");
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{e}");
    let empty = r.empty_dict_source(DateCandidates::new(None));
    let _ = empty.segment_candidates(&kanade_text::u16s("はし"), 5);
    // ID が接続表の外でも誤り
    fs::write(d.join("data/system.kdic"), words()).unwrap();
    fs::write(d.join("data/connection.kcon"), kcon(2)).unwrap();
    assert!(r.dict_source_with(DateCandidates::new(None)).is_err());
    fs::write(d.join("data/connection.kcon"), kcon(4)).unwrap();
    let ok = r.dict_source_with(DateCandidates::new(None)).expect("正しい辞書は読める");
    assert!(ok.segment_candidates(&kanade_text::u16s("はし"), 5).iter().any(|c| *c == kanade_text::u16s("橋")));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn broken_expanded_copy_is_expanded_again() {
    let d = dir("again");
    fs::write(d.join("data/system.kdic.kgz"), gz(&words())).unwrap();
    fs::write(d.join("data/connection.kcon"), kcon(4)).unwrap();
    fs::write(d.join("data/pos.kpos"), kpos()).unwrap();
    let r = res(&d);
    r.dict_source_with(DateCandidates::new(None)).expect("展開して読める");
    // 展開したものを途中で切る（更新時刻は .kgz より新しいまま）
    let out = d.join("cache/system.kdic");
    let b = fs::read(&out).unwrap();
    fs::write(&out, &b[..b.len() / 2]).unwrap();
    r.dict_source_with(DateCandidates::new(None)).expect("展開し直して読める");
    assert_eq!(fs::read(&out).unwrap(), words());
    // .kgz そのものが壊れていれば誤り（serve は語の無い候補で動く）
    fs::write(d.join("data/system.kdic.kgz"), b"not gzip").unwrap();
    fs::write(&out, &b[..10]).unwrap();
    assert!(r.dict_source_with(DateCandidates::new(None)).is_err());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn settings_program_is_found_beside_the_packaged_engine() {
    use kanade_server::resources::settings_beside;
    use std::path::Path;
    let exe = Path::new("/opt/kanade/bin/kanade-engine");
    assert_eq!(settings_beside(exe, false), Some(Path::new("/opt/kanade/bin/kanade-settings").to_path_buf()));
    assert_eq!(settings_beside(exe, true), Some(Path::new("/opt/kanade").join("settings").join("Kanade.Settings.exe")));
}
