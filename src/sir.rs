//! Semantic Intermediate Representation (SIR).
//!
//! A language-independent, typed IR. The TypeScript front end lowers into
//! this, and the Go back end generates from it. Designed to grow: add new
//! `SirType`, `SirStmt`, `SirExpr` variants for classes, generics, async, etc.
//! without changing the overall structure.

#[derive(Debug, Clone, PartialEq)]
pub enum SirType {
    Number,
    String,
    Boolean,
    Void,
    Array(Box<SirType>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SirModule {
    pub functions: Vec<SirFunction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SirFunction {
    pub name: String,
    pub params: Vec<SirParam>,
    pub return_type: SirType,
    pub body: Vec<SirStmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SirParam {
    pub name: String,
    pub ty: SirType,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SirStmt {
    Let {
        name: String,
        ty: SirType,
        init: Option<SirExpr>,
    },
    Assign {
        name: String,
        value: SirExpr,
    },
    If {
        cond: SirExpr,
        then: Vec<SirStmt>,
        else_: Vec<SirStmt>,
    },
    ForOf {
        var: String,
        var_ty: SirType,
        iter: SirExpr,
        body: Vec<SirStmt>,
    },
    Return(Option<SirExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum SirBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SirUnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SirExpr {
    NumberLit(f64),
    StringLit(String),
    BoolLit(bool),
    Var(String),
    Binary {
        op: SirBinOp,
        left: Box<SirExpr>,
        right: Box<SirExpr>,
    },
    Unary {
        op: SirUnOp,
        expr: Box<SirExpr>,
    },
    Call {
        name: String,
        args: Vec<SirExpr>,
    },
    ArrayLit(Vec<SirExpr>),
    Index {
        target: Box<SirExpr>,
        index: Box<SirExpr>,
    },
}
