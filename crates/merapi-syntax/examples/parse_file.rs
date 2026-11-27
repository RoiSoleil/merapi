use merapi_diag::{Emitter, Format, Mode};
use merapi_span::SourceMap;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: parse_file <file.java> [merapi|javac|ecj]");
        std::process::exit(2);
    };
    let mode = args
        .next()
        .and_then(|m| Mode::parse(&m))
        .unwrap_or(Mode::Javac);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(2);
        }
    };
    let start = std::time::Instant::now();
    let parse = merapi_syntax::parse_with(
        &text,
        merapi_syntax::ParseOptions::for_path(std::path::Path::new(&path)),
    );
    let elapsed = start.elapsed();
    let sources = SourceMap::new();
    let file = sources.add(path.clone(), text.as_str());
    let mut emitter = Emitter::new(mode, Format::for_mode(mode, false));
    for diagnostic in parse.diagnostics(file) {
        print!("{}", emitter.emit(&diagnostic, &sources));
    }
    if std::env::var("MERAPI_TREE").is_ok() {
        print!("{}", merapi_syntax::debug_tree(&parse.syntax_node()));
    }
    eprintln!("parsed {} bytes in {:?}", text.len(), elapsed);
}
