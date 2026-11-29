//! 段②: zenz のネイティブとの境の記録（testdata/lm、dictool lm-record）を再生して Kotlin と全列一致すること
//! （docs/RUST-PHASE2.md 手順 6）。辞書（KANADE_DICT_DIR）が無いときは飛ばさず失敗にする。

use kanade_tool::lm::{env_meta, lm_check, lm_files};
use kanade_tool::{dict_dir, repo_root, Dict};

#[test]
fn lm_replay_matches_kotlin() {
    let files = lm_files(&repo_root());
    assert_eq!(files.len(), 5, "testdata/lm の記録の数");
    let dir = dict_dir().unwrap_or_else(|e| {
        panic!(
            "{e}。辞書が無いので testdata/lm の {} ファイルを流せない（飛ばしにはしない）",
            files.len()
        )
    });
    let d = Dict::open(&dir).unwrap();
    let env = env_meta(&repo_root(), &dir);
    let mut total = 0;
    for f in &files {
        let (n, m, diffs) = lm_check(&d.converter, f, &env).unwrap();
        assert!(
            diffs.is_empty() && m == n,
            "{}: {m}/{n}\n{}",
            f.display(),
            diffs.join("\n")
        );
        total += n;
    }
    assert_eq!(total, 1498 + 150, "文×方式の列の数");
}
