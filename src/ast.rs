#[derive(Debug, Clone)]
pub struct Program {
    pub queue_order: Vec<String>,
    pub lets: Vec<Let>,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
pub struct Let {
    pub name: String,
    pub expr: Expr,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub name: String,
    pub when: Option<Expr>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

// TODO: use the line on note/tag/stop for trace output, for now only set/add/if report it
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Stmt {
    Set {
        var: String,
        expr: Expr,
        line: usize,
    },
    Add {
        var: String,
        expr: Expr,
        line: usize,
    },
    Note {
        expr: Expr,
        line: usize,
    },
    Tag {
        expr: Expr,
        line: usize,
    },
    Stop {
        line: usize,
    },
    If {
        cond: Expr,
        then: Vec<Stmt>,
        els: Vec<Stmt>,
        line: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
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
    In,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Var(String, usize),
    Neg(Box<Expr>, usize),
    Not(Box<Expr>, usize),
    Bin(BinOp, Box<Expr>, Box<Expr>, usize),
    Call(String, Vec<Expr>, usize),
}
