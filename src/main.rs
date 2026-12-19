mod sir;
mod lower;
mod codegen;
mod runner;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: polymorph <file.ts>");
        std::process::exit(1);
    }
    let path = Path::new(&args[1]);
    let source_text = std::fs::read_to_string(path).expect("read source");

    let allocator = Allocator::default();
    let source_type = SourceType::ts();
    let ret = Parser::new(&allocator, &source_text, source_type).parse();
    if !ret.diagnostics.is_empty() {
        eprintln!("parse diagnostics: {:?}", ret.diagnostics);
        std::process::exit(1);
    }

    let module = match lower::lower_program(&ret.program) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("lower error: {}", e.message);
            std::process::exit(1);
        }
    };

    let go_source = codegen::generate_go(&module);

    let calls_json = std::env::var("POLYMORPH_CALLS").unwrap_or_else(|_| "[[2,3],[10,20]]".to_string());

    match runner::run_diff(path, &module, &go_source, &calls_json) {
        Ok(diff) => {
            println!("TS: {}", diff.ts_output);
            println!("Go: {}", diff.go_output);
            if diff.matched {
                println!("MATCH ✓");
            } else {
                println!("MISMATCH ✗");
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("diff error: {e}");
            std::process::exit(1);
        }
    }
}
