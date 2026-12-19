mod sir;
mod lower;
mod codegen;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

fn main() {
    let source_text = r#"
function add(a: number, b: number): number {
  return a + b;
}
"#;

    let allocator = Allocator::default();
    let source_type = SourceType::ts();
    let ret = Parser::new(&allocator, source_text, source_type).parse();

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

    println!("{}", codegen::generate_go(&module));
}
