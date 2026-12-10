//! 共通試験（docs/GOLDEN.md）の engine の層と host の層が Kotlin の記録と全件一致すること。本物の辞書の場面に KANADE_DICT_DIR が要る（無ければ飛ばしで失敗）

use kanade_tool::golden::*;
use kanade_tool::repo_root;

#[test]
fn engine_layer_matches_kotlin() {
    let root = repo_root();
    let allowed = Allowed::load(&root).unwrap();
    let files = golden_files(&root);
    let (mut scenes, mut matched, mut unsupported) = (0, 0, 0);
    let (mut host_scenes, mut host_matched) = (0, 0);
    let mut diffs = Vec::new();
    let mut log_scenes = 0;
    for f in &files {
        let rep = check_golden_file(f, &allowed).unwrap();
        if rep.name == "engine-log.jsonl" {
            log_scenes = rep.scenes;
        }
        scenes += rep.scenes;
        matched += rep.matched;
        host_scenes += rep.host_scenes;
        host_matched += rep.host_matched;
        unsupported += rep.unsupported;
        assert_eq!(rep.skipped, 0, "{}", rep.summary());
        diffs.extend(rep.diffs.iter().map(|d| format!("{}\n{d}", rep.summary())));
    }
    // 再変換・typo の 24 場面（engine-reconv）を含む
    assert!(scenes >= 398, "engine の層の場面が少ない: {scenes}");
    // 入力の記録の場面（各ステップの log まで比べる）
    assert!(log_scenes >= 77, "入力の記録の場面が少ない: {log_scenes}");
    assert_eq!(
        matched,
        scenes,
        "一致しない場面がある:\n{}",
        diffs.join("\n")
    );
    // host の層（seeds 26・fuzz 100・host-special 32・host-afuzz 50・host-voice 86・host-front 13）
    assert!(host_scenes >= 307, "host の層の場面が少ない: {host_scenes}");
    assert_eq!(host_matched, host_scenes, "host の層に一致しない場面がある:\n{}", diffs.join("\n"));
    assert_eq!(unsupported, 0, "未対応の場面がある");
    // 入力の記録の JSON はバイトで比べる
    let (lines, log_diffs) = log_json_check(&root).unwrap();
    assert!(lines >= 583 && log_diffs.is_empty(), "log-json.txt: {lines} 行\n{}", log_diffs.join("\n"));
}
