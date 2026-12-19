use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

fn main() {
    let source_text = r#"
function add(a: number, b: number): number {
  return a + b;
}
const x = add(2, 3);
"#;

    let allocator = Allocator::default();
    let source_type = SourceType::ts();
    let parser = Parser::new(&allocator, source_text, source_type);
    let ret = parser.parse();

    if !ret.diagnostics.is_empty() {
        eprintln!("parse diagnostics: {:?}", ret.diagnostics);
        std::process::exit(1);
    }

    println!("{:#?}", ret.program);
}
