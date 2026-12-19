//! Lower oxc TypeScript AST into the Semantic Intermediate Representation.

use oxc_ast::ast::*;
use oxc_span::GetSpan;
use crate::sir::*;

#[derive(Debug)]
pub struct LowerError {
    pub message: String,
}

impl LowerError {
    fn new(msg: impl Into<String>) -> Self {
        Self { message: msg.into() }
    }
}

pub fn lower_program(program: &Program) -> Result<SirModule, LowerError> {
    let mut functions = Vec::new();
    for stmt in &program.body {
        match stmt {
            Statement::FunctionDeclaration(f) => {
                if f.r#declare || f.r#async || f.generator {
                    return Err(LowerError::new(
                        "only plain (non-async, non-generator) function declarations are supported",
                    ));
                }
                functions.push(lower_function(f)?);
            }
            Statement::ExportDeclaration(_) | Statement::ExportNamedDeclaration(_) | Statement::ExportDefaultDeclaration(_) | Statement::ExportAllDeclaration(_) => {
                return Err(LowerError::new(
                    "export declarations are not supported as entry forms; use top-level non-exported function declarations",
                ));
            }
            Statement::VariableDeclaration(_) => {
                return Err(LowerError::new(
                    "top-level variable declarations are not supported yet",
                ));
            }
            _ => {
                return Err(LowerError::new(format!(
                    "unsupported top-level statement at {}; entry point must be a top-level non-exported function declaration",
                    stmt.span().start
                )));
            }
        }
    }
    if functions.is_empty() {
        return Err(LowerError::new("no top-level function declarations found"));
    }
    Ok(SirModule { functions })
}

fn lower_function(f: &Function) -> Result<SirFunction, LowerError> {
    let name = f
        .id
        .as_ref()
        .map(|id| id.name.to_string())
        .ok_or_else(|| LowerError::new("anonymous function not supported"))?;

    let mut params = Vec::new();
    for p in &f.params.items {
        let pname = match &p.pattern {
            BindingPattern::BindingIdentifier(id) => id.name.to_string(),
            _ => return Err(LowerError::new("destructured parameters not supported")),
        };
        let ty = p
            .type_annotation
            .as_ref()
            .map(|t| resolve_ts_type(&t.type_annotation))
            .transpose()?
            .ok_or_else(|| LowerError::new(format!("parameter '{pname}' needs a type annotation")))?;
        params.push(SirParam { name: pname, ty });
    }

    let return_type = f
        .return_type
        .as_ref()
        .map(|t| resolve_ts_type(&t.type_annotation))
        .transpose()?
        .unwrap_or(SirType::Void);

    let body = match &f.body {
        Some(b) => lower_block(&b.statements)?,
        None => Vec::new(),
    };

    Ok(SirFunction { name, params, return_type, body })
}

fn resolve_ts_type(t: &TSType) -> Result<SirType, LowerError> {
    match t {
        TSType::TSNumberKeyword(_) => Ok(SirType::Number),
        TSType::TSStringKeyword(_) => Ok(SirType::String),
        TSType::TSBooleanKeyword(_) => Ok(SirType::Boolean),
        TSType::TSVoidKeyword(_) => Ok(SirType::Void),
        TSType::TSArrayType(arr) => {
            let inner = resolve_ts_type(&arr.element_type)?;
            Ok(SirType::Array(Box::new(inner)))
        }
        _ => Err(LowerError::new(format!(
            "unsupported type annotation at {}",
            t.span().start
        ))),
    }
}

fn lower_block(stmts: &[Statement]) -> Result<Vec<SirStmt>, LowerError> {
    let mut out = Vec::new();
    for s in stmts {
        lower_stmt(s, &mut out)?;
    }
    Ok(out)
}

fn lower_stmt(s: &Statement, out: &mut Vec<SirStmt>) -> Result<(), LowerError> {
    match s {
        Statement::VariableDeclaration(v) => {
            for d in &v.declarations {
                let name = match &d.id {
                    BindingPattern::BindingIdentifier(id) => id.name.to_string(),
                    _ => return Err(LowerError::new("destructuring not supported")),
                };
                let init = d.init.as_ref().map(lower_expr).transpose()?;
                let ty = match &d.type_annotation {
                    Some(t) => resolve_ts_type(&t.type_annotation)?,
                    None => infer_expr_type(init.as_ref())?,
                };
                out.push(SirStmt::Let { name, ty, init });
            }
            Ok(())
        }
        Statement::ExpressionStatement(es) => {
            if let Expression::AssignmentExpression(assign) = &es.expression {
                let name = match &assign.left {
                    AssignmentTarget::AssignmentTargetIdentifier(id) => id.name.to_string(),
                    _ => return Err(LowerError::new("only simple variable assignment supported")),
                };
                let value = lower_expr(&assign.right)?;
                out.push(SirStmt::Assign { name, value });
                Ok(())
            } else {
                Err(LowerError::new("unsupported expression statement"))
            }
        }
        Statement::IfStatement(if_s) => {
            let cond = lower_expr(&if_s.test)?;
            let then = lower_block_stmts(&if_s.consequent)?;
            let else_ = match &if_s.alternate {
                Some(alt) => lower_block_stmts(alt)?,
                None => Vec::new(),
            };
            out.push(SirStmt::If { cond, then, else_ });
            Ok(())
        }
        Statement::ForOfStatement(fo) => {
            let var = match &fo.left {
                ForStatementLeft::VariableDeclaration(vd) => {
                    let d = vd.declarations.first().ok_or_else(|| LowerError::new("empty for-of"))?;
                    match &d.id {
                        BindingPattern::BindingIdentifier(id) => id.name.to_string(),
                        _ => return Err(LowerError::new("destructuring in for-of not supported")),
                    }
                }
                _ => return Err(LowerError::new("for-of must declare a variable")),
            };
            let iter = lower_expr(&fo.right)?;
            let body = lower_block_stmts(&fo.body)?;
            let var_ty = infer_iter_elem_type(&iter)?;
            out.push(SirStmt::ForOf { var, var_ty, iter, body });
            Ok(())
        }
        Statement::ReturnStatement(r) => {
            let expr = r.argument.as_ref().map(lower_expr).transpose()?;
            out.push(SirStmt::Return(expr));
            Ok(())
        }
        Statement::BlockStatement(b) => {
            let inner = lower_block(&b.body)?;
            out.extend(inner);
            Ok(())
        }
        _ => Err(LowerError::new(format!(
            "unsupported statement at {}",
            s.span().start
        ))),
    }
}

fn lower_block_stmts(s: &Statement) -> Result<Vec<SirStmt>, LowerError> {
    match s {
        Statement::BlockStatement(b) => lower_block(&b.body),
        other => {
            let mut v = Vec::new();
            lower_stmt(other, &mut v)?;
            Ok(v)
        }
    }
}

fn infer_expr_type(e: Option<&SirExpr>) -> Result<SirType, LowerError> {
    let e = e.ok_or_else(|| LowerError::new("variable needs a type annotation or initializer"))?;
    match e {
        SirExpr::NumberLit(_) => Ok(SirType::Number),
        SirExpr::StringLit(_) => Ok(SirType::String),
        SirExpr::BoolLit(_) => Ok(SirType::Boolean),
        SirExpr::ArrayLit(elems) => {
            let first = elems.first().ok_or_else(|| LowerError::new("cannot infer empty array type"))?;
            Ok(SirType::Array(Box::new(expr_type(first)?)))
        }
        other => Err(LowerError::new(format!(
            "cannot infer type of expression: {other:?}"
        ))),
    }
}

fn expr_type(e: &SirExpr) -> Result<SirType, LowerError> {
    match e {
        SirExpr::NumberLit(_) => Ok(SirType::Number),
        SirExpr::StringLit(_) => Ok(SirType::String),
        SirExpr::BoolLit(_) => Ok(SirType::Boolean),
        _ => Err(LowerError::new("cannot infer type")),
    }
}

fn infer_iter_elem_type(iter: &SirExpr) -> Result<SirType, LowerError> {
    match iter {
        SirExpr::ArrayLit(elems) => {
            let first = elems.first().ok_or_else(|| LowerError::new("cannot infer empty array element type"))?;
            expr_type(first)
        }
        _ => Err(LowerError::new("for-of over non-array not supported yet")),
    }
}

fn lower_expr(e: &Expression) -> Result<SirExpr, LowerError> {
    match e {
        Expression::NumericLiteral(n) => Ok(SirExpr::NumberLit(n.value)),
        Expression::StringLiteral(s) => Ok(SirExpr::StringLit(
            s.value.as_str().map(|v| v.to_string()).unwrap_or_else(|| s.value.display().to_string()),
        )),
        Expression::BooleanLiteral(b) => Ok(SirExpr::BoolLit(b.value)),
        Expression::Identifier(id) => Ok(SirExpr::Var(id.name.to_string())),
        Expression::BinaryExpression(b) => {
            let op = lower_binop(b.operator)?;
            Ok(SirExpr::Binary {
                op,
                left: Box::new(lower_expr(&b.left)?),
                right: Box::new(lower_expr(&b.right)?),
            })
        }
        Expression::LogicalExpression(l) => {
            let op = match l.operator {
                LogicalOperator::And => SirBinOp::And,
                LogicalOperator::Or => SirBinOp::Or,
                LogicalOperator::Coalesce => {
                    return Err(LowerError::new("?? (nullish coalescing) not supported yet"));
                }
            };
            Ok(SirExpr::Binary {
                op,
                left: Box::new(lower_expr(&l.left)?),
                right: Box::new(lower_expr(&l.right)?),
            })
        }
        Expression::UnaryExpression(u) => {
            let op = match u.operator {
                UnaryOperator::UnaryNegation => SirUnOp::Neg,
                UnaryOperator::LogicalNot => SirUnOp::Not,
                _ => return Err(LowerError::new("unsupported unary operator")),
            };
            Ok(SirExpr::Unary { op, expr: Box::new(lower_expr(&u.argument)?) })
        }
        Expression::CallExpression(c) => {
            let name = match &c.callee {
                Expression::Identifier(id) => id.name.to_string(),
                _ => return Err(LowerError::new("only direct function calls supported")),
            };
            let mut args = Vec::new();
            for a in &c.arguments {
                let expr = a.as_expression().ok_or_else(|| LowerError::new("spread args not supported"))?;
                args.push(lower_expr(expr)?);
            }
            Ok(SirExpr::Call { name, args })
        }
        Expression::ArrayExpression(a) => {
            let mut elems = Vec::new();
            for el in &a.elements {
                let expr = el.as_expression().ok_or_else(|| LowerError::new("spread/holes not supported"))?;
                elems.push(lower_expr(expr)?);
            }
            Ok(SirExpr::ArrayLit(elems))
        }
        Expression::ComputedMemberExpression(m) => Ok(SirExpr::Index {
            target: Box::new(lower_expr(&m.object)?),
            index: Box::new(lower_expr(&m.expression)?),
        }),
        Expression::ParenthesizedExpression(p) => lower_expr(&p.expression),
        _ => Err(LowerError::new(format!(
            "unsupported expression at {}",
            e.span().start
        ))),
    }
}

fn lower_binop(op: BinaryOperator) -> Result<SirBinOp, LowerError> {
    match op {
        BinaryOperator::Addition => Ok(SirBinOp::Add),
        BinaryOperator::Subtraction => Ok(SirBinOp::Sub),
        BinaryOperator::Multiplication => Ok(SirBinOp::Mul),
        BinaryOperator::Division => Ok(SirBinOp::Div),
        BinaryOperator::Equality => Ok(SirBinOp::Eq),
        BinaryOperator::Inequality => Ok(SirBinOp::Ne),
        BinaryOperator::LessThan => Ok(SirBinOp::Lt),
        BinaryOperator::LessEqualThan => Ok(SirBinOp::Le),
        BinaryOperator::GreaterThan => Ok(SirBinOp::Gt),
        BinaryOperator::GreaterEqualThan => Ok(SirBinOp::Ge),
        _ => Err(LowerError::new(format!("unsupported binary operator: {op:?}"))),
    }
}
