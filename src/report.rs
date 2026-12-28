use crate::book::Book;
use crate::interp::{DEFAULT_QUEUE, Outcome};
use std::collections::BTreeMap;

pub struct Row<'a> {
    pub book: &'a Book,
    pub outcome: Outcome,
}

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{:.1}", n)
    }
}

// queue -> rows, rows sorted by priority desc then id
fn group<'r, 'a>(rows: &'r [Row<'a>]) -> BTreeMap<&'r str, Vec<&'r Row<'a>>> {
    let mut groups: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        groups
            .entry(r.outcome.state.queue.as_str())
            .or_default()
            .push(r);
    }
    for v in groups.values_mut() {
        v.sort_by(|a, b| {
            b.outcome
                .state
                .priority
                .partial_cmp(&a.outcome.state.priority)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.book.id.cmp(&b.book.id))
        });
    }
    groups
}

// same order as the text report: queues alphabetical, default queue last
fn ordered<'r, 'a>(rows: &'r [Row<'a>]) -> Vec<&'r Row<'a>> {
    let groups = group(rows);
    let mut out = Vec::new();
    for (q, items) in &groups {
        if *q != DEFAULT_QUEUE {
            out.extend(items.iter().copied());
        }
    }
    if let Some(items) = groups.get(DEFAULT_QUEUE) {
        out.extend(items.iter().copied());
    }
    out
}

fn csv_field(s: &str) -> String {
    // spreadsheets treat these as formulas
    let guarded;
    let s = if s.starts_with(['=', '+', '-', '@']) {
        guarded = format!("'{}", s);
        guarded.as_str()
    } else {
        s
    };
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv(rows: &[Row]) -> String {
    let mut out = String::from("id,title,queue,priority,minutes,tags,notes\n");
    for r in ordered(rows) {
        let st = &r.outcome.state;
        let cols = [
            csv_field(&r.book.id),
            csv_field(&r.book.title),
            csv_field(&st.queue),
            fmt_num(st.priority),
            fmt_num(st.minutes),
            csv_field(&st.tags.join(";")),
            csv_field(&st.notes.join(" | ")),
        ];
        out.push_str(&cols.join(","));
        out.push('\n');
    }
    out
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_list(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|s| json_str(s)).collect();
    format!("[{}]", parts.join(", "))
}

pub fn json(rows: &[Row]) -> String {
    let mut items = Vec::new();
    for r in ordered(rows) {
        let st = &r.outcome.state;
        items.push(format!(
            "  {{\"id\": {}, \"title\": {}, \"queue\": {}, \"priority\": {}, \"minutes\": {}, \"tags\": {}, \"notes\": {}}}",
            json_str(&r.book.id),
            json_str(&r.book.title),
            json_str(&st.queue),
            fmt_num(st.priority),
            fmt_num(st.minutes),
            json_list(&st.tags),
            json_list(&st.notes)
        ));
    }
    if items.is_empty() {
        return "[]\n".to_string();
    }
    format!("[\n{}\n]\n", items.join(",\n"))
}

pub fn why(book: &Book, outcome: &Outcome, year: f64) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{}  {} ({})\n",
        book.id,
        book.title,
        fmt_num(book.year)
    ));
    out.push_str(&format!(
        "value {}, loans {}, severity {}, age {}\n",
        fmt_num(book.value),
        fmt_num(book.loans),
        fmt_num(book.severity),
        fmt_num(year - book.year)
    ));
    if book.damage.is_empty() {
        out.push_str("damage: none recorded\n");
    } else {
        out.push_str(&format!("damage: {}\n", book.damage.join(", ")));
    }
    out.push('\n');
    for t in &outcome.trace {
        out.push_str(t);
        out.push('\n');
    }
    if let Some(r) = &outcome.stopped_by {
        out.push_str(&format!("(stopped by rule \"{}\")\n", r));
    }
    let st = &outcome.state;
    out.push_str(&format!(
        "\n=> queue {}, priority {}, {} min\n",
        st.queue,
        fmt_num(st.priority),
        fmt_num(st.minutes)
    ));
    out
}

pub fn text(rows: &[Row]) -> String {
    let groups = group(rows);
    let mut out = String::new();

    // default queue goes last, it's the boring one
    let mut names: Vec<&str> = groups
        .keys()
        .copied()
        .filter(|q| *q != DEFAULT_QUEUE)
        .collect();
    if groups.contains_key(DEFAULT_QUEUE) {
        names.push(DEFAULT_QUEUE);
    }

    for q in names {
        let items = &groups[q];
        out.push_str(&format!("== {} ({}) ==\n", q, items.len()));
        for r in items {
            let st = &r.outcome.state;
            let mut line = format!(
                "  {:<6} {} ({})",
                r.book.id,
                r.book.title,
                fmt_num(r.book.year)
            );
            if q != DEFAULT_QUEUE {
                line.push_str(&format!("  pri {}", fmt_num(st.priority)));
            }
            if st.minutes != 0.0 {
                line.push_str(&format!("  {} min", fmt_num(st.minutes)));
            }
            if !st.tags.is_empty() {
                line.push_str(&format!("  [{}]", st.tags.join(", ")));
            }
            out.push_str(&line);
            out.push('\n');
            for n in &st.notes {
                out.push_str(&format!("         - {}\n", n));
            }
        }
        out.push('\n');
    }

    let repair = rows
        .iter()
        .filter(|r| r.outcome.state.queue != DEFAULT_QUEUE)
        .count();
    let minutes: f64 = rows.iter().map(|r| r.outcome.state.minutes).sum();
    out.push_str(&format!(
        "{} books, {} need attention, about {} minutes of bench time\n",
        rows.len(),
        repair,
        fmt_num(minutes)
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quoting() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn csv_formula_guard() {
        assert_eq!(csv_field("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_field("-1 day, 2"), "\"'-1 day, 2\"");
        assert_eq!(csv_field("a=b"), "a=b");
    }

    #[test]
    fn json_escaping() {
        assert_eq!(json_str("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(json_str("\u{1}"), "\"\\u0001\"");
        assert_eq!(
            json_list(&["x".to_string(), "y".to_string()]),
            "[\"x\", \"y\"]"
        );
    }

    #[test]
    fn empty_json() {
        assert_eq!(json(&[]), "[]\n");
    }
}
