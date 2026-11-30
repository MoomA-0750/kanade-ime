//! cargo run --example check -- <gguf|whisper|onnx|tokens> <file>...
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let f = match a.first().map(String::as_str) {
        Some("gguf") => kanade_modelcheck::check_gguf,
        Some("whisper") => kanade_modelcheck::check_whisper,
        Some("onnx") => kanade_modelcheck::check_onnx,
        Some("tokens") => kanade_modelcheck::check_tokens,
        _ => {
            eprintln!("check <gguf|whisper|onnx|tokens> <file>...");
            std::process::exit(2)
        }
    };
    for p in &a[1..] {
        match f(std::path::Path::new(p)) {
            Ok(()) => println!("ok {p}"),
            Err(e) => println!("NG {p}: {e}"),
        }
    }
}
