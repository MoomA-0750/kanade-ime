//! 共通試験（docs/GOLDEN.md）の engine の層が Kotlin の記録と全件一致すること。本物の辞書の場面に KANADE_DICT_DIR が要る（無ければ飛ばしで失敗）

use kanade_tool::golden::*;
use kanade_tool::repo_root;

#[test]
fn engine_layer_matches_kotlin() {
    let root = repo_root();
    let allowed = Allowed::load(&root).unwrap();
    let files = golden_files(&root);
    let (mut scenes, mut matched, mut unsupported) = (0, 0, 0);
    let mut diffs = Vec::new();
    for f in &files {
        let rep = check_golden_file(f, &allowed).unwrap();
        scenes += rep.scenes;
        matched += rep.matched;
        unsupported += rep.unsupported;
        assert_eq!(rep.skipped, 0, "{}", rep.summary());
        diffs.extend(rep.diffs.iter().map(|d| format!("{}\n{d}", rep.summary())));
    }
    assert!(scenes >= 296, "engine の層の場面が少ない: {scenes}");
    assert_eq!(
        matched,
        scenes,
        "一致しない場面がある:\n{}",
        diffs.join("\n")
    );
    // host の層（seeds・fuzz）は未対応として数える（フェーズ 3）
    assert!(unsupported >= 126, "host の層の場面の数: {unsupported}");
}
