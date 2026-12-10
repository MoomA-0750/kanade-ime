//! kanade-tool: 辞書を読んで変換し、Kotlin 版の記録と比べる（docs/RUST-PHASE1.md）
//!
//! ```text
//! kanade-tool check                 N-best・逆引き・表・ローマ字を全部比べる（辞書は KANADE_DICT_DIR）
//! kanade-tool nbest-check [ファイル…] testdata/nbest の N-best を比べる
//! kanade-tool romaji-check          testdata/romaji を比べる（辞書は要らない）
//! kanade-tool golden check [--socket] [ファイル…] 共通試験の engine の層・host の層を Rust で流して比べる（辞書は要らない。--socket は host の層を AF_UNIX のソケット越しに）
//! kanade-tool convert <かな…>        辞書だけの N-best を出す
//! kanade-tool bench                 評価セットの読みで辞書だけの変換の時間を測る
//! kanade-tool lm-check [ファイル…]    testdata/lm の zenz のネイティブとの境の記録を再生して比べる（辞書は KANADE_DICT_DIR）
//! kanade-tool eval-zenzai <tsv…>      本物の zenz で dictool eval-zenzai と同じ方式を数える（KANADE_ZENZ_LIB・KANADE_ZENZ_MODEL）
//! kanade-tool eval-context <tsv…>     本物の zenz で dictool eval-context と同じものを数える
//! kanade-tool zenz-stress <tsv> [文の数] 本物の zenz で中断を繰り返し、止めずに流した答えと比べる（docs/RUST-PHASE3A.md）
//! kanade-tool bench-engine [周]       engine 層の場面で 1 キーの時間を測る（辞書は要らない）。zenz の時間は eval-zenzai の表
//! ```

#[cfg(feature = "sherpa-probe")]
mod sherpa_probe;
use kanade_dict::{ReverseDictionary, SystemDictionary};
use kanade_tool::*;
use std::path::PathBuf;
use std::process::ExitCode;

fn print(rep: &Report) -> bool {
    println!("{}", rep.summary());
    for d in &rep.diffs {
        println!("  違い: {d}");
    }
    rep.ok()
}

fn need_dict(files: &[PathBuf]) -> Result<PathBuf, String> {
    dict_dir().map_err(|e| {
        format!(
            "{e}。辞書が無いので {} 件の記録を流せない（失敗にする）",
            count_records(files)
        )
    })
}

fn nbest(files: Vec<PathBuf>) -> Result<bool, String> {
    let dir = need_dict(&files)?;
    let d = Dict::open(&dir).map_err(|e| e.to_string())?;
    let mut ok = true;
    let (mut total, mut matched) = (0, 0);
    for f in &files {
        let rep = check_nbest(&d, &dir, f)?;
        total += rep.total;
        matched += rep.matched;
        ok &= print(&rep);
    }
    println!("N-best の計: {matched}/{total} 読みが一致");
    Ok(ok && total > 0)
}

fn others(root: &std::path::Path) -> Result<bool, String> {
    let files = reverse_files(root);
    let dir = need_dict(&files)?;
    let rev = ReverseDictionary::new(
        SystemDictionary::open(dir.join("reverse.kdic")).map_err(|e| e.to_string())?,
    );
    let mut ok = true;
    for f in &files {
        ok &= print(&check_reverse(&rev, &dir, f)?);
    }
    let d = Dict::open(&dir).map_err(|e| e.to_string())?;
    for f in &typo_files(root) {
        ok &= print(&check_typo(&d, &dir, f)?);
    }
    ok &= print(&check_tables(
        &dir,
        &root.join("testdata/nbest/tables.tsv"),
    )?);
    Ok(ok)
}

fn romaji(root: &std::path::Path) -> Result<bool, String> {
    let mut ok = true;
    let files = romaji_files(root);
    for f in &files {
        ok &= print(&check_romaji(f)?);
    }
    Ok(ok && !files.is_empty())
}

/// 共通試験の engine の層と host の層を流す
fn golden(root: &std::path::Path, files: &[String]) -> Result<bool, String> {
    let files_all = files.is_empty();
    let files: Vec<PathBuf> = if files.is_empty() {
        golden::golden_files(root)
    } else {
        files.iter().map(PathBuf::from).collect()
    };
    let allowed = golden::Allowed::load(root)?;
    let (mut scenes, mut matched, mut unsupported, mut skipped, mut allowed_n) = (0, 0, 0, 0, 0);
    let (mut host_scenes, mut host_matched) = (0, 0);
    let mut ok = true;
    for f in &files {
        let rep = golden::check_golden_file(f, &allowed)?;
        println!("{}", rep.summary());
        for d in &rep.diffs {
            println!("  {d}");
        }
        scenes += rep.scenes;
        matched += rep.matched;
        host_scenes += rep.host_scenes;
        host_matched += rep.host_matched;
        unsupported += rep.unsupported;
        skipped += rep.skipped;
        allowed_n += rep.allowed;
        ok &= rep.ok();
    }
    if files_all {
        let (n, diffs) = golden::log_json_check(root)?;
        println!("log-json.txt: {n} 行をバイトで比べた。違い {}", diffs.len());
        for d in &diffs {
            println!("  {d}");
        }
        ok &= diffs.is_empty() && n > 0;
    }
    println!("計: engine の層 {matched}/{scenes}、host の層 {host_matched}/{host_scenes} 場面一致（許した違い {allowed_n}）。未対応 {unsupported}（合格に含めない）、飛ばし {skipped}");
    Ok(ok && scenes > 0)
}

fn lm_check(root: &std::path::Path, files: &[String]) -> Result<bool, String> {
    let files: Vec<PathBuf> = if files.is_empty() {
        lm::lm_files(root)
    } else {
        files.iter().map(PathBuf::from).collect()
    };
    let dir = dict_dir()?;
    let d = Dict::open(&dir).map_err(|e| e.to_string())?;
    let env = lm::env_meta(root, &dir);
    let (mut total, mut matched, mut clean) = (0, 0, true);
    for f in &files {
        let (n, m, diffs) = lm::lm_check(&d.converter, f, &env)?;
        clean &= diffs.is_empty();
        println!(
            "{}: {m}/{n} 列が一致",
            f.file_name().unwrap().to_string_lossy()
        );
        for x in diffs.iter().take(30) {
            println!("  違い: {x}");
        }
        total += n;
        matched += m;
    }
    println!(
        "lm の計: {matched}/{total} 列が一致（文×方式。入力のバイト列を順に照らし、1位を比べた）"
    );
    Ok(total > 0 && matched == total && clean)
}

fn eval_lm(root: &std::path::Path, args: &[String], context: bool) -> Result<bool, String> {
    let d = Dict::open(&dict_dir()?).map_err(|e| e.to_string())?;
    let mut ok = !args.is_empty();
    for tsv in args {
        // dictool と同じく評価セットごとに開き直す（KV の使い回しを評価セットの間で持ち越さない）
        let mut m = lm::open_zenz(root)?;
        let tsv = PathBuf::from(tsv);
        let name = tsv.file_stem().unwrap().to_string_lossy().to_string();
        if context {
            let r = lm::eval_context(root, &mut m, &d.converter, &tsv)?;
            println!(
                "{name}: 件数 {}: 辞書だけ {}、zenz 文脈なし {}、zenz 文脈あり {}（Kotlin と照らした文×方式 {}/{}、引けない {}）",
                r.n, r.dict_hit, r.no_ctx, r.with_ctx, r.compared, 2 * r.n, r.missing
            );
            for x in &r.differ {
                println!("  Kotlin と1位が違う: {x}");
            }
            ok &= r.ok();
        } else {
            let (n, dict, res) = lm::eval_zenzai(root, &mut m, &d.converter, &tsv)?;
            lm::print_zenzai(&name, n, dict, &res);
            ok &= lm::zenzai_ok(n, &res);
        }
    }
    Ok(ok)
}

fn zenz_stress(root: &std::path::Path, args: &[String]) -> Result<bool, String> {
    let tsv = args.first().ok_or("zenz-stress <tsv> [文の数]")?;
    let limit = args.get(1).and_then(|s| s.parse().ok());
    let d = Dict::open(&dict_dir()?).map_err(|e| e.to_string())?;
    let rep = stress::zenz_stress(root, d.converter, std::path::Path::new(tsv), limit)?;
    print!("{rep}");
    Ok(rep.ok())
}

fn bench_engine(root: &std::path::Path, rounds: usize) -> Result<bool, String> {
    let files: Vec<PathBuf> = golden::golden_files(root)
        .into_iter()
        .filter(|f| {
            f.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("engine-"))
        })
        .collect();
    let b = golden::bench_engine(&files, rounds)?;
    let mut t = b.handle_ns.clone();
    t.sort_unstable();
    let us = |ns: u64| format!("{:.2}", ns as f64 / 1000.0);
    println!(
        "engine 層 {} 場面、{rounds} 周（最初の 1 周は温め）",
        b.scenes
    );
    println!(
        "handle {} 回: 中央値 {}µs、95% {}µs、99% {}µs、平均 {}µs、1 周 {:.1}ms",
        t.len(),
        us(t[t.len() / 2]),
        us(t[t.len() * 95 / 100]),
        us(t[t.len() * 99 / 100]),
        us(t.iter().sum::<u64>() / t.len() as u64),
        b.round_ms
    );
    Ok(true)
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = repo_root();
    match args.first().map(|s| s.as_str()) {
        Some("check") => {
            let a = nbest(nbest_files(&root))?;
            let b = others(&root)?;
            let c = romaji(&root)?;
            Ok(a && b && c)
        }
        Some("nbest-check") => {
            let files = if args.len() > 1 { args[1..].iter().map(PathBuf::from).collect() } else { nbest_files(&root) };
            nbest(files)
        }
        Some("romaji-check") => romaji(&root),
        Some("golden") if args.get(1).map(|s| s.as_str()) == Some("check") => {
            // --socket: host の層の場面を本物の AF_UNIX のソケット越しに流す（kanade-server の SocketServer）
            let socket = args[2..].iter().any(|a| a == "--socket");
            set_socket_mode(socket);
            let rest: Vec<String> = args[2..].iter().filter(|a| *a != "--socket").cloned().collect();
            golden(&root, &rest)
        }
        Some("convert") => {
            let d = Dict::open(&dict_dir()?).map_err(|e| e.to_string())?;
            for input in &args[1..] {
                let r = kanade_text::u16s(input);
                let t = std::time::Instant::now();
                let res = d.converter.convert(&r, 10);
                println!("{input} ({:.2}ms)", t.elapsed().as_secs_f64() * 1000.0);
                for c in res {
                    let segs: Vec<String> = d.segmenter.segments(&c.words).iter().map(|s| kanade_text::lossy(&s.surface)).collect();
                    let words: Vec<String> = c.words.iter().map(|w| kanade_text::lossy(&w.surface)).collect();
                    println!("  {}\t{}\t{}\t文節: {}", c.cost, kanade_text::lossy(&c.text()), words.join("|"), segs.join(" / "));
                }
            }
            Ok(true)
        }
        Some("bench") => {
            let d = Dict::open(&dict_dir()?).map_err(|e| e.to_string())?;
            for f in nbest_files(&root) {
                let text = std::fs::read_to_string(&f).map_err(|e| e.to_string())?;
                let readings = nbest_readings(&text);
                let (med, p95) = bench(&d, &readings, 5);
                println!("{}: {} 読み。辞書だけの変換（10 件）の中央値 {med:.3}ms、95% {p95:.3}ms", f.file_name().unwrap().to_string_lossy(), readings.len());
            }
            Ok(true)
        }
        Some("lm-check") => lm_check(&root, &args[1..]),
        Some("eval-zenzai") => eval_lm(&root, &args[1..], false),
        Some("eval-context") => eval_lm(&root, &args[1..], true),
        Some("zenz-stress") => zenz_stress(&root, &args[1..]),
        #[cfg(feature = "sherpa-probe")]
        Some("sherpa-probe") => sherpa_probe::run(&args[1..]),
        Some("bench-engine") => bench_engine(&root, args.get(1).and_then(|s| s.parse().ok()).unwrap_or(6)),
        _ => Err("使い方: kanade-tool check | nbest-check [ファイル…] | romaji-check | golden check [ファイル…] | convert <かな…> | bench | lm-check [ファイル…] | eval-zenzai <tsv…> | eval-context <tsv…> | zenz-stress <tsv> [文の数] | bench-engine [周]".into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("一致しないものがある");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
