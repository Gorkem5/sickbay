use crate::ast::*;
use crate::lexer::{LexError, Tok, Token, lex};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub col: usize,
    pub msg: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)
    }
}

impl From<LexError> for ParseError {
    fn from(e: LexError) -> Self {
        ParseError {
            line: e.line,
            col: e.col,
            msg: e.msg,
        }
    }
}

const KEYWORDS: &[&str] = &[
    "let", "rule", "when", "set", "add", "note", "tag", "stop", "if", "else", "and", "or", "not",
    "in", "true", "false",
];

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

pub fn parse(src: &str) -> Result<Program, ParseError> {
    let toks = lex(src.strip_prefix('\u{feff}').unwrap_or(src))?;
    let mut p = Parser { toks, pos: 0 };
    p.program()
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn line(&self) -> usize {
        self.toks[self.pos].line
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        let t = &self.toks[self.pos];
        Err(ParseError {
            line: t.line,
            col: t.col,
            msg: msg.into(),
        })
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == kw)
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, t: Tok, what: &str) -> Result<(), ParseError> {
        if *self.peek() == t {
            self.bump();
            Ok(())
        } else {
            self.err(format!("expected {}", what))
        }
    }

    fn describe(&self) -> String {
        match self.peek() {
            Tok::Eof => "end of file".to_string(),
            Tok::Ident(s) => format!("'{}'", s),
            Tok::Str(s) => format!("string \"{}\"", s),
            Tok::Num(n) => format!("number {}", n),
            other => {
                let sym = match other {
                    Tok::LBrace => "{",
                    Tok::RBrace => "}",
                    Tok::LParen => "(",
                    Tok::RParen => ")",
                    Tok::Comma => ",",
                    Tok::Assign => "=",
                    Tok::Eq => "==",
                    Tok::Ne => "!=",
                    Tok::Lt => "<",
                    Tok::Le => "<=",
                    Tok::Gt => ">",
                    Tok::Ge => ">=",
                    Tok::Plus => "+",
                    Tok::Minus => "-",
                    Tok::Star => "*",
                    Tok::Slash => "/",
                    _ => "?",
                };
                format!("'{}'", sym)
            }
        }
    }

    fn ident(&mut self, what: &str) -> Result<String, ParseError> {
        match self.peek().clone() {
            Tok::Ident(s) if !KEYWORDS.contains(&s.as_str()) => {
                self.bump();
                Ok(s)
            }
            _ => self.err(format!("expected {}, found {}", what, self.describe())),
        }
    }

    fn program(&mut self) -> Result<Program, ParseError> {
        let mut prog = Program {
            queue_order: vec![],
            lets: vec![],
            rules: vec![],
        };
        // Only recognize this at the top level. Existing lets can still
        // use "queues" as a name.
        if self.eat_kw("queues") {
            loop {
                let Tok::Str(name) = self.peek() else {
                    return self.err("expected queue name in quotes");
                };
                if prog.queue_order.contains(name) {
                    return self.err(format!("duplicate queue \"{}\"", name));
                }
                prog.queue_order.push(name.clone());
                self.bump();
                if matches!(self.peek(), Tok::Str(_)) {
                    return self.err("expected ',' between queue names");
                }
                if *self.peek() != Tok::Comma {
                    break;
                }
                self.bump();
            }
        }
        while *self.peek() != Tok::Eof {
            let line = self.line();
            if self.eat_kw("let") {
                let name = self.ident("a name after 'let'")?;
                self.expect(Tok::Assign, "'='")?;
                let expr = self.expr()?;
                prog.lets.push(Let { name, expr, line });
            } else if self.eat_kw("rule") {
                prog.rules.push(self.rule(line)?);
            } else if self.is_kw("queues") {
                return self.err("'queues' can only appear once, at the start of the file");
            } else {
                return self.err(format!(
                    "expected 'let' or 'rule', found {}",
                    self.describe()
                ));
            }
        }
        Ok(prog)
    }

    fn rule(&mut self, line: usize) -> Result<Rule, ParseError> {
        let name = match self.peek().clone() {
            Tok::Str(s) => {
                self.bump();
                s
            }
            _ => return self.err("expected rule name in quotes"),
        };
        self.expect(Tok::LBrace, "'{'")?;
        let when = if self.eat_kw("when") {
            Some(self.expr()?)
        } else {
            None
        };
        let body = self.block_body()?;
        Ok(Rule {
            name,
            when,
            body,
            line,
        })
    }

    // statements up to and including the closing brace
    fn block_body(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut out = vec![];
        loop {
            if *self.peek() == Tok::RBrace {
                self.bump();
                return Ok(out);
            }
            if *self.peek() == Tok::Eof {
                return self.err("unclosed '{'");
            }
            out.push(self.stmt()?);
        }
    }

    fn stmt(&mut self) -> Result<Stmt, ParseError> {
        let line = self.line();
        if self.eat_kw("set") {
            let var = self.ident("a variable name after 'set'")?;
            self.expect(Tok::Assign, "'='")?;
            let expr = self.expr()?;
            Ok(Stmt::Set { var, expr, line })
        } else if self.eat_kw("add") {
            let var = self.ident("a variable name after 'add'")?;
            let expr = self.expr()?;
            Ok(Stmt::Add { var, expr, line })
        } else if self.eat_kw("note") {
            Ok(Stmt::Note {
                expr: self.expr()?,
                line,
            })
        } else if self.eat_kw("tag") {
            Ok(Stmt::Tag {
                expr: self.expr()?,
                line,
            })
        } else if self.eat_kw("stop") {
            Ok(Stmt::Stop { line })
        } else if self.eat_kw("if") {
            self.if_rest(line)
        } else if self.is_kw("when") {
            self.err("'when' must come first in the rule, and only once")
        } else {
            self.err(format!("expected a statement, found {}", self.describe()))
        }
    }

    fn if_rest(&mut self, line: usize) -> Result<Stmt, ParseError> {
        let cond = self.expr()?;
        self.expect(Tok::LBrace, "'{' after the condition")?;
        let then = self.block_body()?;
        let mut els = vec![];
        if self.eat_kw("else") {
            if self.is_kw("if") {
                let l = self.line();
                self.bump();
                els.push(self.if_rest(l)?);
            } else {
                self.expect(Tok::LBrace, "'{' after else")?;
                els = self.block_body()?;
            }
        }
        Ok(Stmt::If {
            cond,
            then,
            els,
            line,
        })
    }

    fn expr(&mut self) -> Result<Expr, ParseError> {
        self.or_expr()
    }

    fn or_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.and_expr()?;
        while self.is_kw("or") {
            let line = self.line();
            self.bump();
            let right = self.and_expr()?;
            left = Expr::Bin(BinOp::Or, Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn and_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.not_expr()?;
        while self.is_kw("and") {
            let line = self.line();
            self.bump();
            let right = self.not_expr()?;
            left = Expr::Bin(BinOp::And, Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn not_expr(&mut self) -> Result<Expr, ParseError> {
        if self.is_kw("not") {
            let line = self.line();
            self.bump();
            let inner = self.not_expr()?;
            return Ok(Expr::Not(Box::new(inner), line));
        }
        self.cmp_expr()
    }

    fn cmp_expr(&mut self) -> Result<Expr, ParseError> {
        let left = self.sum()?;
        let op = match self.peek() {
            Tok::Eq => BinOp::Eq,
            Tok::Ne => BinOp::Ne,
            Tok::Lt => BinOp::Lt,
            Tok::Le => BinOp::Le,
            Tok::Gt => BinOp::Gt,
            Tok::Ge => BinOp::Ge,
            Tok::Ident(s) if s == "in" => BinOp::In,
            _ => return Ok(left),
        };
        let line = self.line();
        self.bump();
        let right = self.sum()?;
        let chained = matches!(
            self.peek(),
            Tok::Eq | Tok::Ne | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge
        );
        if chained {
            return self.err("comparisons can't be chained, use 'and'");
        }
        Ok(Expr::Bin(op, Box::new(left), Box::new(right), line))
    }

    fn sum(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.term()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => return Ok(left),
            };
            let line = self.line();
            self.bump();
            let right = self.term()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right), line);
        }
    }

    fn term(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                _ => return Ok(left),
            };
            let line = self.line();
            self.bump();
            let right = self.unary()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right), line);
        }
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if *self.peek() == Tok::Minus {
            let line = self.line();
            self.bump();
            let inner = self.unary()?;
            return Ok(Expr::Neg(Box::new(inner), line));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        let line = self.line();
        match self.peek().clone() {
            Tok::Num(n) => {
                self.bump();
                Ok(Expr::Num(n))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Expr::Str(s))
            }
            Tok::LParen => {
                self.bump();
                let e = self.expr()?;
                self.expect(Tok::RParen, "')'")?;
                Ok(e)
            }
            Tok::Ident(s) if s == "true" => {
                self.bump();
                Ok(Expr::Bool(true))
            }
            Tok::Ident(s) if s == "false" => {
                self.bump();
                Ok(Expr::Bool(false))
            }
            Tok::Ident(_) => {
                let name = self.ident("a value")?;
                if *self.peek() == Tok::LParen {
                    self.bump();
                    let mut args = vec![];
                    if *self.peek() != Tok::RParen {
                        loop {
                            args.push(self.expr()?);
                            if *self.peek() == Tok::Comma {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(Tok::RParen, "')' after arguments")?;
                    Ok(Expr::Call(name, args, line))
                } else {
                    Ok(Expr::Var(name, line))
                }
            }
            _ => self.err(format!("expected a value, found {}", self.describe())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_example() {
        let src = r#"
            let rare = 150
            rule "wet" {
              when any_of(damage, "water", "mould") and severity >= 2
              set queue = "isolate"
              add priority 50
              note "check for mould"
              if value > rare { tag "rare" } else { tag "common" }
            }
            rule "all" { stop }
        "#;
        let p = parse(src).unwrap();
        assert_eq!(p.lets.len(), 1);
        assert_eq!(p.rules.len(), 2);
        assert_eq!(p.rules[0].body.len(), 4);
        assert!(p.rules[0].when.is_some());
        assert!(p.rules[1].when.is_none());
    }

    #[test]
    fn bom_at_start_of_rules() {
        assert!(parse("\u{feff}rule \"r\" { stop }").is_ok());
    }

    #[test]
    fn queue_order_is_optional_and_does_not_reserve_a_let_name() {
        let p = parse("let queues = 2\nlet total = queues + 1").unwrap();
        assert!(p.queue_order.is_empty());
        let p = parse("# desk\nqueues \"urgent, wet\",\n \"rebind\"\nlet limit = 2").unwrap();
        assert_eq!(p.queue_order, ["urgent, wet", "rebind"]);
    }

    #[test]
    fn malformed_queue_order() {
        assert!(
            parse("queues \"a\" \"b\"")
                .unwrap_err()
                .msg
                .contains("expected ','")
        );
        for src in ["queues", "queues bench", "queues \"a\","] {
            assert!(parse(src).unwrap_err().msg.contains("queue name in quotes"));
        }
        let e = parse("queues \"a\",\n  \"a\"").unwrap_err();
        assert_eq!((e.line, e.col), (2, 3));
        assert!(e.msg.contains("duplicate queue"));
        for src in ["queues \"a\"\nqueues \"b\"", "rule \"r\" {}\nqueues \"a\""] {
            assert!(parse(src).unwrap_err().msg.contains("at the start"));
        }
    }

    #[test]
    fn precedence() {
        let p = parse("let x = 1 + 2 * 3 < 8 and not false or true").unwrap();
        // top level should be Or
        match &p.lets[0].expr {
            Expr::Bin(BinOp::Or, _, _, _) => {}
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn else_if_chain() {
        let p = parse("rule \"r\" { if a { stop } else if b { stop } else { stop } }").unwrap();
        match &p.rules[0].body[0] {
            Stmt::If { els, .. } => assert!(matches!(els[0], Stmt::If { .. })),
            _ => panic!(),
        }
    }

    #[test]
    fn chained_comparison_and_late_when() {
        let e = parse("let x = 1 < 2 < 3").unwrap_err();
        assert!(e.msg.contains("chained"));
        let e = parse("rule \"r\" { stop when true }").unwrap_err();
        assert!(e.msg.contains("'when' must come first"));
        let e = parse("rule \"r\" { stop ) }").unwrap_err();
        assert!(e.msg.contains("found ')'"));
    }

    #[test]
    fn errors_have_positions() {
        let e = parse("rule \"x\" {\n  set = 3\n}").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.msg.contains("variable name"));
        let e = parse("rule \"x\" { stop").unwrap_err();
        assert!(e.msg.contains("unclosed"));
        let e = parse("banana").unwrap_err();
        assert!(e.msg.contains("expected 'let' or 'rule'"));
    }
}
