//! 辞書・zenz の場所と読み込み（Kotlin の `DesktopResources`・`ZenzReranker.libraryFile`）。
//! 辞書は Android 版の assets と同じもの。gzip のまま（`.kgz`）置いてあればキャッシュのフォルダへ展開する（`.kgz` が新しければ展開し直す）

use kanade_convert::{KanaKanjiConverter, Segmenter};
use kanade_dict::{ConnectionMatrix, PosTable, ReverseDictionary, SymbolTable, SystemDictionary};
use kanade_engine::{DateCandidates, DictSource};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Resources {
    pub data: PathBuf,
    pub cache: PathBuf,
}

/// 辞書のフォルダの既定。Windows は `%LOCALAPPDATA%\Kanade\data`、`KANADE_DATA`、実行ファイルの隣の `../data`、なければリポジトリのビルド結果
pub fn default_data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("KANADE_DATA") {
        return PathBuf::from(p);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Kanade").join("data");
    }
    if let Some(root) = std::env::current_exe().ok().and_then(|e| e.parent()?.parent().map(Path::to_path_buf)) {
        if root.join("data").is_dir() {
            return root.join("data");
        }
    }
    PathBuf::from("app/build/generated/kanadeAssets")
}

pub fn default_cache_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Kanade").join("cache");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "macos") {
        return home.join("Library/Caches/Kanade");
    }
    std::env::var_os("XDG_CACHE_HOME").filter(|s| !s.is_empty()).map_or_else(|| home.join(".cache"), PathBuf::from).join("kanade")
}

/// zenz のネイティブの置き場所。`KANADE_ZENZ_LIB`、なければ実行ファイルの隣の `../native/`、なければ手元の組み立て
pub fn zenz_library() -> PathBuf {
    if let Some(p) = std::env::var_os("KANADE_ZENZ_LIB") {
        return PathBuf::from(p);
    }
    let name = if cfg!(windows) {
        "kanade_zenz.dll"
    } else if cfg!(target_os = "macos") {
        "libkanade_zenz.dylib"
    } else {
        "libkanade_zenz.so"
    };
    if let Some(root) = std::env::current_exe().ok().and_then(|e| e.parent()?.parent().map(Path::to_path_buf)) {
        let p = root.join("native").join(name);
        if p.exists() {
            return p;
        }
    }
    PathBuf::from(".cache/host-zenz").join(name)
}

/// whisper のネイティブ（`KANADE_WHISPER_LIB`、なければ zenz の隣の kanade_whisper。Kotlin の `DesktopVoice.libraryFile`）
pub fn whisper_library() -> PathBuf {
    if let Some(p) = std::env::var_os("KANADE_WHISPER_LIB") {
        return PathBuf::from(p);
    }
    let name = if cfg!(windows) {
        "kanade_whisper.dll"
    } else if cfg!(target_os = "macos") {
        "libkanade_whisper.dylib"
    } else {
        "libkanade_whisper.so"
    };
    let zenz = zenz_library();
    match zenz.parent() {
        Some(d) if d != Path::new(".cache/host-zenz") => d.join(name),
        _ => PathBuf::from(".cache/host-whisper").join(name),
    }
}

/// sherpa-onnx の C API（`KANADE_SHERPA_LIB`、なければ zenz の隣。onnxruntime は同じフォルダ）
pub fn sherpa_library() -> PathBuf {
    if let Some(p) = std::env::var_os("KANADE_SHERPA_LIB") {
        return PathBuf::from(p);
    }
    let name = if cfg!(windows) {
        "sherpa-onnx-c-api.dll"
    } else if cfg!(target_os = "macos") {
        "libsherpa-onnx-c-api.dylib"
    } else {
        "libsherpa-onnx-c-api.so"
    };
    zenz_library().parent().map_or_else(|| PathBuf::from(name), |d| d.join(name))
}

/// 設定の画面を開く実行ファイル。`KANADE_SETTINGS`、なければ配布物の中の決まった場所（無ければ None）。
/// Kotlin 版は起動の命令の `-Dkanade.settings` で渡していた。Windows の起動の命令（レジストリ）には環境変数を書けないので、場所から決める
pub fn settings_program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KANADE_SETTINGS") {
        return Some(PathBuf::from(p));
    }
    std::env::current_exe().ok().and_then(|e| settings_beside(&e, cfg!(windows))).filter(|p| p.exists())
}

/// 配布物の `<root>/bin/kanade-engine` から見た設定の画面: Windows は `<root>\settings\Kanade.Settings.exe`、ほかは `<root>/bin/kanade-settings`
pub fn settings_beside(exe: &Path, windows: bool) -> Option<PathBuf> {
    let bin = exe.parent()?;
    if windows {
        Some(bin.parent()?.join("settings").join("Kanade.Settings.exe"))
    } else {
        Some(bin.join("kanade-settings"))
    }
}

impl Resources {
    pub fn new(data: PathBuf) -> Self {
        Resources { data, cache: default_cache_dir() }
    }

    /// zenz のモデル（なければ None）
    pub fn zenz_model(&self) -> Option<PathBuf> {
        Some(self.data.join("zenz.gguf")).filter(|p| p.exists())
    }

    /// 辞書のファイルの実体の場所（なければ `.kgz` を展開する）。`again` なら、展開したものが新しくても展開し直す（展開したものが壊れていたとき）
    fn file_with(&self, name: &str, again: bool) -> io::Result<PathBuf> {
        let plain = self.data.join(name);
        if plain.exists() {
            return Ok(plain);
        }
        let gz = self.data.join(format!("{name}.kgz"));
        if !gz.exists() {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} も {} もない", plain.display(), gz.display())));
        }
        let out = self.cache.join(name);
        let fresh = !again && match (fs::metadata(&out).and_then(|m| m.modified()), fs::metadata(&gz).and_then(|m| m.modified())) {
            (Ok(o), Ok(g)) => o >= g,
            _ => false,
        };
        if !fresh {
            fs::create_dir_all(&self.cache)?;
            // 展開の途中のファイルを読まれないよう、一時ファイルに書いて置き換える（プロセスごとに名前を替える）
            let tmp = self.cache.join(format!("{name}.part{}", std::process::id()));
            let done = (|| -> io::Result<()> {
                let mut input = flate2::read::GzDecoder::new(io::BufReader::with_capacity(1 << 16, fs::File::open(&gz)?));
                let mut w = io::BufWriter::with_capacity(1 << 16, fs::File::create(&tmp)?);
                io::copy(&mut input, &mut w)?;
                io::Write::flush(&mut w)?;
                drop(w);
                fs::rename(&tmp, &out)
            })();
            if let Err(e) = done {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
        Ok(out)
    }

    fn table(&self, name: &str) -> Arc<SymbolTable> {
        let t = fs::read_to_string(self.data.join(name)).map(|s| SymbolTable::parse(&s)).unwrap_or_else(|_| SymbolTable::parse(""));
        Arc::new(t)
    }

    /// 辞書の候補（Kotlin の `candidateSource`）。日付の候補の時刻は呼ぶ側が渡す（`None` なら出さない）
    pub fn dict_source(&self, now: Option<kanade_engine::DateTime>) -> io::Result<DictSource> {
        self.dict_source_with(DateCandidates::new(now))
    }

    /// 日付の候補の出し方（固定の時刻か、引くたびの時計か）を渡す
    /// 辞書は開くときに中を全部確かめる（壊れていれば誤り。引くときに範囲の外を読まない）。
    /// 展開したものが壊れていたら（途中で切れた・書き換わった）、`.kgz` から 1 回だけ展開し直す
    pub fn dict_source_with(&self, dates: DateCandidates) -> io::Result<DictSource> {
        let (dict, conn, pos) = match self.open_dict(false) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => self.open_dict(true).map_err(|e2| {
                io::Error::new(io::ErrorKind::InvalidData, format!("{e}（展開し直しても {e2}）"))
            })?,
            Err(e) => return Err(e),
        };
        let mut source = self.source_from(dict, conn, pos, dates);
        source.set_reverse(self.reverse());
        Ok(source)
    }

    /// 辞書のファイルが無い・壊れているときの、語の無い候補（かなと記号・絵文字・英語の表だけ）。エンジンを止めずに動かし続ける
    pub fn empty_dict_source(&self, dates: DateCandidates) -> DictSource {
        self.source_from(SystemDictionary::empty(), ConnectionMatrix::empty(), PosTable::default(), dates)
    }

    /// 表記→読みの逆引き（再変換）。無い・壊れていれば None（Kanade が確定した文とかなだけ再変換できる）
    fn reverse(&self) -> Option<ReverseDictionary> {
        let open = |again| self.file_with("reverse.kdic", again).ok().and_then(|p| SystemDictionary::open(p).ok());
        let dict = open(false).or_else(|| open(true))?;
        dict.release_pages();
        Some(ReverseDictionary::new(dict))
    }

    fn open_dict(&self, again: bool) -> io::Result<(SystemDictionary, ConnectionMatrix, PosTable)> {
        let invalid = |name: &str, e: &dyn std::fmt::Display| io::Error::new(io::ErrorKind::InvalidData, format!("{name}: {e}"));
        let dict = SystemDictionary::open(self.file_with("system.kdic", again)?).map_err(|e| invalid("system.kdic", &e))?;
        let conn = ConnectionMatrix::open(self.file_with("connection.kcon", again)?).map_err(|e| invalid("connection.kcon", &e))?;
        dict.check_ids(conn.size()).map_err(|e| invalid("system.kdic", &e))?;
        dict.release_pages();
        let pos = PosTable::read(&fs::read(self.file_with("pos.kpos", again)?)?).map_err(|e| invalid("pos.kpos", &e))?;
        Ok((dict, conn, pos))
    }

    fn source_from(&self, dict: SystemDictionary, conn: ConnectionMatrix, pos: PosTable, dates: DateCandidates) -> DictSource {
        DictSource::new(
            KanaKanjiConverter::new(dict, conn),
            Segmenter::new(pos),
            self.table("symbol.ksym"),
            self.table("emoji.ksym"),
            dates,
            self.table("english.ksym"),
        )
    }
}
