//! Generate Go source (stdlib-only) from the Semantic Intermediate Representation.

use crate::sir::*;

pub fn generate_go(module: &SirModule) -> String {
    let mut out = String::new();
    out.push_str("package main\n\n");
    out.push_str("import (\n\t\"encoding/json\"\n\t\"fmt\"\n\t\"os\"\n)\n\n");

    for f in &module.functions {
        out.push_str(&gen_function(f));
        out.push('\n');
    }

    out.push_str(&gen_main(module));
    out
}

fn go_type(t: &SirType) -> String {
    match t {
        SirType::Number => "float64".to_string(),
        SirType::String => "string".to_string(),
        SirType::Boolean => "bool".to_string(),
        SirType::Void => "".to_string(),
        SirType::Array(inner) => format!("[]{}", go_type(inner)),
    }
}

fn gen_function(f: &SirFunction) -> String {
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{} {}", p.name, go_type(&p.ty)))
        .collect();
    let ret = match &f.return_type {
        SirType::Void => "".to_string(),
        t => format!(" {}", go_type(t)),
    };
    let mut s = format!("func {}({}){} {{\n", f.name, params.join(", "), ret);
    for stmt in &f.body {
        s.push_str(&gen_stmt(stmt, 1));
    }
    s.push_str("}\n");
    s
}

fn indent(level: usize) -> String {
    "\t".repeat(level)
}

fn gen_stmt(stmt: &SirStmt, level: usize) -> String {
    let ind = indent(level);
    match stmt {
        SirStmt::Let { name, ty, init } => {
            let decl = match ty {
                SirType::Void => format!("var {} int", name),
                t => format!("var {} {}", name, go_type(t)),
            };
            match init {
                Some(e) => format!("{}{} = {}\n", ind, decl, gen_expr(e)),
                None => format!("{}{}\n", ind, decl),
            }
        }
        SirStmt::Assign { name, value } => {
            format!("{}{} = {}\n", ind, name, gen_expr(value))
        }
        SirStmt::If { cond, then, else_ } => {
            let mut s = format!("{}if {} {{\n", ind, gen_expr(cond));
            for st in then {
                s.push_str(&gen_stmt(st, level + 1));
            }
            if else_.is_empty() {
                s.push_str(&format!("{}}}\n", ind));
            } else {
                s.push_str(&format!("{}}} else {{\n", ind));
                for st in else_ {
                    s.push_str(&gen_stmt(st, level + 1));
                }
                s.push_str(&format!("{}}}\n", ind));
            }
            s
        }
        SirStmt::ForOf { var, var_ty, iter, body } => {
            let mut s = format!("{}for _, {} := range {} {{\n", ind, var, gen_expr(iter));
            // var_ty currently unused in Go (range infers it) but kept for future strict typing.
            let _ = var_ty;
            for st in body {
                s.push_str(&gen_stmt(st, level + 1));
            }
            s.push_str(&format!("{}}}\n", ind));
            s
        }
        SirStmt::Return(expr) => match expr {
            Some(e) => format!("{}return {}\n", ind, gen_expr(e)),
            None => format!("{}return\n", ind),
        },
    }
}

fn gen_expr(e: &SirExpr) -> String {
    match e {
        SirExpr::NumberLit(n) => {
            if n.fract() == 0.0 {
                format!("float64({})", *n as i64)
            } else {
                format!("float64({})", n)
            }
        }
        SirExpr::StringLit(s) => format!("{:?}", s),
        SirExpr::BoolLit(b) => b.to_string(),
        SirExpr::Var(name) => name.clone(),
        SirExpr::Binary { op, left, right } => {
            let l = gen_expr(left);
            let r = gen_expr(right);
            match op {
                SirBinOp::Add => format!("({} + {})", l, r),
                SirBinOp::Sub => format!("({} - {})", l, r),
                SirBinOp::Mul => format!("({} * {})", l, r),
                SirBinOp::Div => format!("({} / {})", l, r),
                SirBinOp::Eq => format!("({} == {})", l, r),
                SirBinOp::Ne => format!("({} != {})", l, r),
                SirBinOp::Lt => format!("({} < {})", l, r),
                SirBinOp::Le => format!("({} <= {})", l, r),
                SirBinOp::Gt => format!("({} > {})", l, r),
                SirBinOp::Ge => format!("({} >= {})", l, r),
                SirBinOp::And => format!("({} && {})", l, r),
                SirBinOp::Or => format!("({} || {})", l, r),
            }
        }
        SirExpr::Unary { op, expr } => {
            let e = gen_expr(expr);
            match op {
                SirUnOp::Neg => format!("(-{})", e),
                SirUnOp::Not => format!("(!{})", e),
            }
        }
        SirExpr::Call { name, args } => {
            let a: Vec<String> = args.iter().map(gen_expr).collect();
            format!("{}({})", name, a.join(", "))
        }
        SirExpr::ArrayLit(elems) => {
            let a: Vec<String> = elems.iter().map(gen_expr).collect();
            format!("[]interface{{}}{{{}}}", a.join(", "))
        }
        SirExpr::Index { target, index } => {
            format!("{}[{}]", gen_expr(target), gen_expr(index))
        }
    }
}

fn gen_main(module: &SirModule) -> String {
    // Driver: picks the first function as the entry point, reads JSON array of
    // argument lists from stdin, prints JSON array of results to stdout.
    let entry = module.functions.first();
    let mut s = String::new();
    s.push_str("func main() {\n");
    s.push_str("\tvar calls [][]json.RawMessage\n");
    s.push_str("\tif err := json.NewDecoder(os.Stdin).Decode(&calls); err != nil {\n");
    s.push_str("\t\tfmt.Fprintln(os.Stderr, err)\n\t\tos.Exit(1)\n\t}\n");
    s.push_str("\tvar results []interface{}\n");
    s.push_str("\tfor _, call := range calls {\n");
    if let Some(f) = entry {
        s.push_str(&format!("\t\tif len(call) != {} {{\n", f.params.len()));
        s.push_str(&format!(
            "\t\t\tfmt.Fprintf(os.Stderr, \"expected {} args, got %d\\n\", len(call))\n\t\t\tos.Exit(1)\n\t\t}}\n",
            f.params.len()
        ));
        for (i, p) in f.params.iter().enumerate() {
            s.push_str(&format!("\t\tvar a{} {}\n", i, go_type(&p.ty)));
            s.push_str(&format!(
                "\t\tif err := json.Unmarshal(call[{}], &a{}); err != nil {{\n\t\t\tfmt.Fprintln(os.Stderr, err)\n\t\t\tos.Exit(1)\n\t\t}}\n",
                i, i
            ));
        }
        let call_args: Vec<String> = (0..f.params.len()).map(|i| format!("a{}", i)).collect();
        match &f.return_type {
            SirType::Void => {
                s.push_str(&format!("\t\t{}({})\n", f.name, call_args.join(", ")));
                s.push_str("\t\tresults = append(results, nil)\n");
            }
            _ => {
                s.push_str(&format!(
                    "\t\tresults = append(results, {}({}))\n",
                    f.name,
                    call_args.join(", ")
                ));
            }
        }
    }
    s.push_str("\t}\n");
    s.push_str("\tenc := json.NewEncoder(os.Stdout)\n");
    s.push_str("\tif err := enc.Encode(results); err != nil {\n\t\tfmt.Fprintln(os.Stderr, err)\n\t\tos.Exit(1)\n\t}\n");
    s.push_str("}\n");
    s
}
