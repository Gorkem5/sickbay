use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub year: f64,
    pub value: f64,
    pub loans: f64,
    pub severity: f64,
    pub damage: Vec<String>,
    pub binding: String,
    pub pages: f64,
}

fn split_line(line: &str) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_q {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_q = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_q = true;
        } else if c == ',' {
            fields.push(cur.trim().to_string());
            cur = String::new();
        } else {
            cur.push(c);
        }
    }
    if in_q {
        return Err("unterminated quote".to_string());
    }
    fields.push(cur.trim().to_string());
    Ok(fields)
}

fn num(field: &str, what: &str, row: usize) -> Result<f64, String> {
    field
        .parse::<f64>()
        .map_err(|_| format!("row {}: {} '{}' is not a number", row, what, field))
}

pub fn parse_books(text: &str) -> Result<Vec<Book>, String> {
    // Excel's "CSV UTF-8" puts a BOM at the start
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let (_, header) = lines.next().ok_or("books file is empty")?;
    let header = split_line(header)?;
    let cols: HashMap<String, usize> = header
        .iter()
        .enumerate()
        .map(|(i, h)| (h.to_lowercase(), i))
        .collect();
    for req in ["id", "title", "year", "value", "loans", "severity"] {
        if !cols.contains_key(req) {
            return Err(format!("missing column '{}' in header", req));
        }
    }

    let mut books = Vec::new();
    for (n, line) in lines {
        let row = n + 1;
        let f = split_line(line).map_err(|e| format!("row {}: {}", row, e))?;
        if f.len() != header.len() {
            return Err(format!(
                "row {}: expected {} fields, got {}",
                row,
                header.len(),
                f.len()
            ));
        }
        let get = |name: &str| cols.get(name).map(|&i| f[i].as_str());
        let damage = get("damage")
            .unwrap_or("")
            .split(';')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let pages = match get("pages") {
            Some(p) if !p.is_empty() => num(p, "pages", row)?,
            _ => 0.0,
        };
        books.push(Book {
            id: get("id").unwrap().to_string(),
            title: get("title").unwrap().to_string(),
            year: num(get("year").unwrap(), "year", row)?,
            value: num(get("value").unwrap(), "value", row)?,
            loans: num(get("loans").unwrap(), "loans", row)?,
            severity: num(get("severity").unwrap(), "severity", row)?,
            damage,
            binding: get("binding").unwrap_or("").to_lowercase(),
            pages,
        });
    }
    Ok(books)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_titles() {
        let f = split_line("B1,\"Dune, annotated\",\"say \"\"hi\"\"\",3").unwrap();
        assert_eq!(f, vec!["B1", "Dune, annotated", "say \"hi\"", "3"]);
    }

    #[test]
    fn loads_minimal() {
        let csv = "id,title,year,value,loans,severity,damage\n\
                   B1,Moby Dick,1975,12.5,40,2,Spine;loose pages\n";
        let b = parse_books(csv).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].damage, vec!["spine", "loose pages"]);
        assert_eq!(b[0].pages, 0.0);
        assert_eq!(b[0].binding, "");
    }

    #[test]
    fn example_file_loads() {
        let b = parse_books(include_str!("../examples/returns.csv")).unwrap();
        assert_eq!(b.len(), 21);
        assert_eq!(b[11].title, "Notes on Church Bells, Vol. 2");
        assert!(b[17].damage.is_empty());
    }

    #[test]
    fn utf8_bom_is_ignored() {
        let csv = "\u{feff}id,title,year,value,loans,severity\r\nB1,x,1900,1,1,1\r\n";
        let b = parse_books(csv).unwrap();
        assert_eq!(b[0].id, "B1");
    }

    #[test]
    fn missing_column() {
        let e = parse_books("id,title,year\nB1,x,1900\n").unwrap_err();
        assert!(e.contains("missing column 'value'"));
    }

    #[test]
    fn bad_number_reports_row() {
        let csv = "id,title,year,value,loans,severity\nB1,x,1900,abc,1,1\n";
        let e = parse_books(csv).unwrap_err();
        assert!(e.contains("row 2"));
        assert!(e.contains("value"));
    }

    #[test]
    fn wrong_field_count() {
        let csv = "id,title,year,value,loans,severity\nB1,x,1900\n";
        assert!(parse_books(csv).unwrap_err().contains("expected 6 fields"));
    }
}
