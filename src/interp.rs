use crate::ast::*;
use crate::book::Book;
use std::collections::HashMap;
use std::fmt;

pub const FIELDS: &[&str] = &[
    "id", "title", "year", "value", "loans", "severity", "damage", "binding", "pages", "age",
];
pub const STATE_VARS: &[&str] = &["queue", "priority", "minutes"];
pub const DEFAULT_QUEUE: &str = "shelve";

// name, min args, max args
pub const BUILTINS: &[(&str, usize, usize)] = &[
    ("has", 2, 2),
    ("any_of", 2, usize::MAX),
    ("all_of", 2, usize::MAX),
    ("len", 1, 1),
    ("min", 2, 2),
    ("max", 2, 2),
    ("lower", 1, 1),
    ("contains", 2, 2),
];

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    Str(String),
    Bool(bool),
    List(Vec<String>),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Value::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    write!(f, "{}", *n as i64)
                } else {
                    write!(f, "{}", n)
                }
            }
            Value::Str(s) => write!(f, "{}", s),
            Value::Bool(b) => write!(f, "{}", b),
            Value::List(l) => write!(f, "{}", l.join(", ")),
        }
    }
}

impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Value::Num(_) => "number",
            Value::Str(_) => "text",
            Value::Bool(_) => "boolean",
            Value::List(_) => "list",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunError {
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.msg)
    }
}

// list items are lowercased by the loader, so compare lowercase
fn list_has(list: &[String], needle: &str) -> bool {
    let n = needle.to_lowercase();
    list.contains(&n)
}

fn rerr<T>(line: usize, msg: impl Into<String>) -> Result<T, RunError> {
    Err(RunError {
        line,
        msg: msg.into(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub queue: String,
    pub priority: f64,
    pub minutes: f64,
    pub notes: Vec<String>,
    pub tags: Vec<String>,
}

impl State {
    pub fn new() -> State {
        State {
            queue: DEFAULT_QUEUE.to_string(),
            priority: 0.0,
            minutes: 0.0,
            notes: vec![],
            tags: vec![],
        }
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub state: State,
    pub trace: Vec<String>,
    pub stopped_by: Option<String>,
}

pub struct Interp<'a> {
    prog: &'a Program,
    consts: HashMap<String, Value>,
    year: f64,
}

struct Ctx<'c> {
    book: Option<&'c Book>,
    state: Option<&'c State>,
}

enum Flow {
    Next,
    Stop,
}

impl<'a> Interp<'a> {
    pub fn new(prog: &'a Program, year: f64) -> Result<Interp<'a>, RunError> {
        let mut it = Interp {
            prog,
            consts: HashMap::new(),
            year,
        };
        for l in &prog.lets {
            let v = it.eval(
                &l.expr,
                &Ctx {
                    book: None,
                    state: None,
                },
            )?;
            it.consts.insert(l.name.clone(), v);
        }
        Ok(it)
    }

    pub fn triage(&self, book: &Book) -> Result<Outcome, RunError> {
        let mut state = State::new();
        let mut trace = Vec::new();
        let mut stopped_by = None;

        for rule in &self.prog.rules {
            let fire = match &rule.when {
                Some(w) => {
                    let ctx = Ctx {
                        book: Some(book),
                        state: Some(&state),
                    };
                    let v = self.eval(w, &ctx)?;
                    self.as_bool(v, rule.line, "'when'")?
                }
                None => true,
            };
            if !fire {
                trace.push(format!("rule \"{}\": skipped", rule.name));
                continue;
            }
            trace.push(format!("rule \"{}\": fired", rule.name));
            if let Flow::Stop = self.exec_block(&rule.body, book, &mut state, &mut trace)? {
                stopped_by = Some(rule.name.clone());
                break;
            }
        }
        Ok(Outcome {
            state,
            trace,
            stopped_by,
        })
    }

    fn exec_block(
        &self,
        stmts: &[Stmt],
        book: &Book,
        state: &mut State,
        trace: &mut Vec<String>,
    ) -> Result<Flow, RunError> {
        for s in stmts {
            match s {
                Stmt::Set { var, expr, line } => {
                    let v = self.eval(
                        expr,
                        &Ctx {
                            book: Some(book),
                            state: Some(state),
                        },
                    )?;
                    match var.as_str() {
                        "queue" => match v {
                            Value::Str(q) => {
                                trace.push(format!("  queue: {} -> {}", state.queue, q));
                                state.queue = q;
                            }
                            other => {
                                return rerr(
                                    *line,
                                    format!("queue must be text, got {}", other.type_name()),
                                );
                            }
                        },
                        "priority" | "minutes" => {
                            let n = self.as_num(v, *line, var)?;
                            let slot = if var == "priority" {
                                &mut state.priority
                            } else {
                                &mut state.minutes
                            };
                            trace.push(format!(
                                "  {}: {} -> {}",
                                var,
                                Value::Num(*slot),
                                Value::Num(n)
                            ));
                            *slot = n;
                        }
                        _ => return rerr(*line, format!("can't set '{}'", var)),
                    }
                }
                Stmt::Add { var, expr, line } => {
                    let v = self.eval(
                        expr,
                        &Ctx {
                            book: Some(book),
                            state: Some(state),
                        },
                    )?;
                    let n = self.as_num(v, *line, var)?;
                    let slot = match var.as_str() {
                        "priority" => &mut state.priority,
                        "minutes" => &mut state.minutes,
                        _ => return rerr(*line, format!("can't add to '{}'", var)),
                    };
                    let old = *slot;
                    *slot += n;
                    trace.push(format!(
                        "  {}: {} -> {}",
                        var,
                        Value::Num(old),
                        Value::Num(*slot)
                    ));
                }
                Stmt::Note { expr, line: _ } => {
                    let v = self.eval(
                        expr,
                        &Ctx {
                            book: Some(book),
                            state: Some(state),
                        },
                    )?;
                    trace.push(format!("  note: {}", v));
                    state.notes.push(v.to_string());
                }
                Stmt::Tag { expr, line: _ } => {
                    let v = self.eval(
                        expr,
                        &Ctx {
                            book: Some(book),
                            state: Some(state),
                        },
                    )?;
                    let t = v.to_string();
                    if !state.tags.contains(&t) {
                        trace.push(format!("  tag: {}", t));
                        state.tags.push(t);
                    }
                }
                Stmt::Stop { .. } => {
                    trace.push("  stop".to_string());
                    return Ok(Flow::Stop);
                }
                Stmt::If {
                    cond,
                    then,
                    els,
                    line,
                } => {
                    let v = self.eval(
                        cond,
                        &Ctx {
                            book: Some(book),
                            state: Some(state),
                        },
                    )?;
                    let b = self.as_bool(v, *line, "'if'")?;
                    trace.push(format!("  if (line {}): {}", line, b));
                    let branch = if b { then } else { els };
                    if let Flow::Stop = self.exec_block(branch, book, state, trace)? {
                        return Ok(Flow::Stop);
                    }
                }
            }
        }
        Ok(Flow::Next)
    }

    fn as_bool(&self, v: Value, line: usize, what: &str) -> Result<bool, RunError> {
        match v {
            Value::Bool(b) => Ok(b),
            other => rerr(
                line,
                format!("{} needs true/false, got {}", what, other.type_name()),
            ),
        }
    }

    fn as_num(&self, v: Value, line: usize, what: &str) -> Result<f64, RunError> {
        match v {
            Value::Num(n) => Ok(n),
            other => rerr(
                line,
                format!("{} needs a number, got {}", what, other.type_name()),
            ),
        }
    }

    fn lookup(&self, name: &str, line: usize, ctx: &Ctx) -> Result<Value, RunError> {
        if let Some(st) = ctx.state {
            match name {
                "queue" => return Ok(Value::Str(st.queue.clone())),
                "priority" => return Ok(Value::Num(st.priority)),
                "minutes" => return Ok(Value::Num(st.minutes)),
                _ => {}
            }
        }
        if FIELDS.contains(&name) {
            let b = match ctx.book {
                Some(b) => b,
                None => {
                    return rerr(
                        line,
                        format!("'{}' depends on the book, can't use it in a let", name),
                    );
                }
            };
            return Ok(match name {
                "id" => Value::Str(b.id.clone()),
                "title" => Value::Str(b.title.clone()),
                "year" => Value::Num(b.year),
                "value" => Value::Num(b.value),
                "loans" => Value::Num(b.loans),
                "severity" => Value::Num(b.severity),
                "damage" => Value::List(b.damage.clone()),
                "binding" => Value::Str(b.binding.clone()),
                "pages" => Value::Num(b.pages),
                "age" => Value::Num(self.year - b.year),
                _ => unreachable!(),
            });
        }
        match self.consts.get(name) {
            Some(v) => Ok(v.clone()),
            None => rerr(line, format!("unknown name '{}'", name)),
        }
    }

    fn eval(&self, e: &Expr, ctx: &Ctx) -> Result<Value, RunError> {
        match e {
            Expr::Num(n) => Ok(Value::Num(*n)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Var(name, line) => self.lookup(name, *line, ctx),
            Expr::Neg(inner, line) => {
                let v = self.eval(inner, ctx)?;
                Ok(Value::Num(-self.as_num(v, *line, "'-'")?))
            }
            Expr::Not(inner, line) => {
                let v = self.eval(inner, ctx)?;
                Ok(Value::Bool(!self.as_bool(v, *line, "'not'")?))
            }
            Expr::Bin(op, l, r, line) => self.eval_bin(*op, l, r, *line, ctx),
            Expr::Call(name, args, line) => self.eval_call(name, args, *line, ctx),
        }
    }

    fn eval_bin(
        &self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        line: usize,
        ctx: &Ctx,
    ) -> Result<Value, RunError> {
        if op == BinOp::And || op == BinOp::Or {
            let lv = self.eval(l, ctx)?;
            let lb = self.as_bool(lv, line, "'and'/'or'")?;
            if (op == BinOp::And && !lb) || (op == BinOp::Or && lb) {
                return Ok(Value::Bool(lb));
            }
            let rv = self.eval(r, ctx)?;
            return Ok(Value::Bool(self.as_bool(rv, line, "'and'/'or'")?));
        }

        let lv = self.eval(l, ctx)?;
        let rv = self.eval(r, ctx)?;
        match op {
            BinOp::Eq => Ok(Value::Bool(lv == rv)),
            BinOp::Ne => Ok(Value::Bool(lv != rv)),
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let ord = match (&lv, &rv) {
                    (Value::Num(a), Value::Num(b)) => a.partial_cmp(b),
                    (Value::Str(a), Value::Str(b)) => Some(a.cmp(b)),
                    _ => {
                        return rerr(
                            line,
                            format!("can't compare {} with {}", lv.type_name(), rv.type_name()),
                        );
                    }
                };
                let ord = match ord {
                    Some(o) => o,
                    None => return Ok(Value::Bool(false)),
                };
                Ok(Value::Bool(match op {
                    BinOp::Lt => ord.is_lt(),
                    BinOp::Le => ord.is_le(),
                    BinOp::Gt => ord.is_gt(),
                    _ => ord.is_ge(),
                }))
            }
            BinOp::In => match (&lv, &rv) {
                (Value::Str(s), Value::List(items)) => Ok(Value::Bool(list_has(items, s))),
                (Value::Str(s), Value::Str(hay)) => {
                    Ok(Value::Bool(hay.to_lowercase().contains(&s.to_lowercase())))
                }
                _ => rerr(
                    line,
                    format!(
                        "can't use 'in' with {} and {}",
                        lv.type_name(),
                        rv.type_name()
                    ),
                ),
            },
            BinOp::Add => match (&lv, &rv) {
                (Value::Num(a), Value::Num(b)) => Ok(Value::Num(a + b)),
                (Value::Str(_), _) | (_, Value::Str(_)) => Ok(Value::Str(format!("{}{}", lv, rv))),
                _ => rerr(
                    line,
                    format!("can't add {} and {}", lv.type_name(), rv.type_name()),
                ),
            },
            BinOp::Sub | BinOp::Mul | BinOp::Div => {
                let a = self.as_num(lv, line, "arithmetic")?;
                let b = self.as_num(rv, line, "arithmetic")?;
                match op {
                    BinOp::Sub => Ok(Value::Num(a - b)),
                    BinOp::Mul => Ok(Value::Num(a * b)),
                    _ => {
                        if b == 0.0 {
                            rerr(line, "division by zero")
                        } else {
                            Ok(Value::Num(a / b))
                        }
                    }
                }
            }
            BinOp::And | BinOp::Or => unreachable!(),
        }
    }

    fn eval_call(
        &self,
        name: &str,
        args: &[Expr],
        line: usize,
        ctx: &Ctx,
    ) -> Result<Value, RunError> {
        let spec = BUILTINS.iter().find(|(n, _, _)| *n == name);
        let (min, max) = match spec {
            Some((_, a, b)) => (*a, *b),
            None => return rerr(line, format!("unknown function '{}'", name)),
        };
        if args.len() < min || args.len() > max {
            return rerr(
                line,
                format!("{}() takes {} argument(s), got {}", name, min, args.len()),
            );
        }
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.eval(a, ctx)?);
        }

        match (name, vals.as_slice()) {
            ("has", [Value::List(l), Value::Str(s)]) => Ok(Value::Bool(list_has(l, s))),
            ("any_of", [Value::List(l), rest @ ..]) | ("all_of", [Value::List(l), rest @ ..]) => {
                let mut wanted = Vec::new();
                for v in rest {
                    match v {
                        Value::Str(s) => wanted.push(s),
                        other => {
                            return rerr(
                                line,
                                format!(
                                    "{}() wants text after the list, got {}",
                                    name,
                                    other.type_name()
                                ),
                            );
                        }
                    }
                }
                if name == "any_of" {
                    Ok(Value::Bool(wanted.iter().any(|w| list_has(l, w))))
                } else {
                    Ok(Value::Bool(wanted.iter().all(|w| list_has(l, w))))
                }
            }
            ("len", [Value::List(l)]) => Ok(Value::Num(l.len() as f64)),
            ("len", [Value::Str(s)]) => Ok(Value::Num(s.chars().count() as f64)),
            ("min", [Value::Num(a), Value::Num(b)]) => Ok(Value::Num(a.min(*b))),
            ("max", [Value::Num(a), Value::Num(b)]) => Ok(Value::Num(a.max(*b))),
            ("lower", [Value::Str(s)]) => Ok(Value::Str(s.to_lowercase())),
            ("contains", [Value::Str(h), Value::Str(n)]) => {
                Ok(Value::Bool(h.to_lowercase().contains(&n.to_lowercase())))
            }
            _ => {
                let kinds: Vec<&str> = vals.iter().map(|v| v.type_name()).collect();
                rerr(
                    line,
                    format!("{}() can't take ({})", name, kinds.join(", ")),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn book() -> Book {
        Book {
            id: "B1".into(),
            title: "Atlas of Tides".into(),
            year: 1950.0,
            value: 200.0,
            loans: 3.0,
            severity: 3.0,
            damage: vec!["water".into(), "spine split".into()],
            binding: "cloth".into(),
            pages: 120.0,
        }
    }

    fn run(src: &str) -> Outcome {
        let p = parse(src).unwrap();
        let it = Interp::new(&p, 2026.0).unwrap();
        it.triage(&book()).unwrap()
    }

    fn run_err(src: &str) -> RunError {
        let p = parse(src).unwrap();
        let it = Interp::new(&p, 2026.0).unwrap();
        it.triage(&book()).unwrap_err()
    }

    #[test]
    fn default_when_nothing_matches() {
        let o = run("rule \"none\" { when has(damage, \"mould\") set queue = \"isolate\" }");
        assert_eq!(o.state.queue, "shelve");
        assert_eq!(o.state.priority, 0.0);
    }

    #[test]
    fn rules_run_in_order_and_see_earlier_state() {
        let o = run(r#"
            rule "a" { when has(damage, "water") set queue = "isolate" add priority 40 }
            rule "b" { when queue == "isolate" and value > 100 add priority 10 note "valuable and wet" }
        "#);
        assert_eq!(o.state.queue, "isolate");
        assert_eq!(o.state.priority, 50.0);
        assert_eq!(o.state.notes, vec!["valuable and wet"]);
    }

    #[test]
    fn stop_ends_evaluation() {
        let o = run(r#"
            rule "first" { set queue = "bench" stop }
            rule "never" { set queue = "bin" }
        "#);
        assert_eq!(o.state.queue, "bench");
        assert_eq!(o.stopped_by.as_deref(), Some("first"));
    }

    #[test]
    fn stop_inside_if() {
        let o = run(r#"
            rule "r" { if severity >= 3 { set queue = "bench" stop } set queue = "other" }
        "#);
        assert_eq!(o.state.queue, "bench");
    }

    #[test]
    fn lets_and_arithmetic() {
        let o = run(r#"
            let base = 10
            let per_sev = base * 2
            rule "r" { set minutes = per_sev * severity + age }
        "#);
        // 20 * 3 + 76
        assert_eq!(o.state.minutes, 136.0);
    }

    #[test]
    fn string_concat_and_in() {
        let o = run(r#"
            rule "r" {
              when "tides" in title and "water" in damage
              note "check " + id + " loans=" + loans
              tag "wet"
              tag "wet"
            }
        "#);
        assert_eq!(o.state.notes, vec!["check B1 loans=3"]);
        assert_eq!(o.state.tags, vec!["wet"]);
    }

    #[test]
    fn runtime_errors() {
        let e = run_err("rule \"r\" {\n set queue = 5 }");
        assert_eq!(e.line, 2);
        assert!(e.msg.contains("queue must be text"));
        let e = run_err("rule \"r\" { when severity }");
        assert!(e.msg.contains("true/false"));
        let e = run_err("rule \"r\" { set minutes = 1 / (severity - 3) }");
        assert!(e.msg.contains("division by zero"));
        let e = run_err("rule \"r\" { when has(severity, 1) }");
        assert!(e.msg.contains("can't take"));
        let e = run_err("rule \"r\" { when nope == 1 }");
        assert!(e.msg.contains("unknown name"));
    }

    #[test]
    fn list_builtins_ignore_case() {
        let o = run(r#"
            rule "r" {
              when any_of(damage, "Mould", "WATER") and not all_of(damage, "water", "mould")
                   and has(damage, "Spine Split") and "Water" in damage
              set minutes = max(min(len(damage), 5), 1) + len(title)
            }
        "#);
        assert_eq!(o.state.minutes, 2.0 + 14.0);
    }

    #[test]
    fn let_cannot_use_book_fields() {
        let p = parse("let x = value * 2").unwrap();
        assert!(Interp::new(&p, 2026.0).is_err());
    }

    #[test]
    fn trace_records_changes() {
        let o = run(
            "rule \"r\" { when severity > 1 add priority 5 }\nrule \"q\" { when severity > 9 stop }",
        );
        assert_eq!(
            o.trace,
            vec![
                "rule \"r\": fired",
                "  priority: 0 -> 5",
                "rule \"q\": skipped"
            ]
        );
    }
}
