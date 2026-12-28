use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    LBrace,
    RBrace,
    LParen,
    RParen,
    Comma,
    Assign,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    pub line: usize,
    pub col: usize,
    pub msg: String,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)
    }
}

pub fn lex(src: &str) -> Result<Vec<Token>, LexError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut col = 1;

    while i < chars.len() {
        let c = chars[i];
        let (tl, tc) = (line, col);

        if c == '\n' {
            line += 1;
            col = 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            col += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        if c == '"' {
            let mut s = String::new();
            i += 1;
            col += 1;
            loop {
                if i >= chars.len() || chars[i] == '\n' {
                    return Err(LexError {
                        line: tl,
                        col: tc,
                        msg: "unterminated string".into(),
                    });
                }
                if chars[i] == '"' {
                    i += 1;
                    col += 1;
                    break;
                }
                if chars[i] == '\\' {
                    let esc = chars.get(i + 1).copied();
                    match esc {
                        Some('"') => s.push('"'),
                        Some('\\') => s.push('\\'),
                        Some('n') => s.push('\n'),
                        other => {
                            return Err(LexError {
                                line,
                                col,
                                msg: format!("unknown escape '\\{}'", other.unwrap_or(' ')),
                            });
                        }
                    }
                    i += 2;
                    col += 2;
                    continue;
                }
                s.push(chars[i]);
                i += 1;
                col += 1;
            }
            out.push(Token {
                tok: Tok::Str(s),
                line: tl,
                col: tc,
            });
            continue;
        }

        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            col += i - start;
            match text.parse::<f64>() {
                Ok(n) => out.push(Token {
                    tok: Tok::Num(n),
                    line: tl,
                    col: tc,
                }),
                Err(_) => {
                    return Err(LexError {
                        line: tl,
                        col: tc,
                        msg: format!("bad number '{}'", text),
                    });
                }
            }
            continue;
        }

        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            col += i - start;
            out.push(Token {
                tok: Tok::Ident(text),
                line: tl,
                col: tc,
            });
            continue;
        }

        // operators
        let next = chars.get(i + 1).copied();
        let (tok, len) = match (c, next) {
            ('=', Some('=')) => (Tok::Eq, 2),
            ('!', Some('=')) => (Tok::Ne, 2),
            ('<', Some('=')) => (Tok::Le, 2),
            ('>', Some('=')) => (Tok::Ge, 2),
            ('=', _) => (Tok::Assign, 1),
            ('<', _) => (Tok::Lt, 1),
            ('>', _) => (Tok::Gt, 1),
            ('{', _) => (Tok::LBrace, 1),
            ('}', _) => (Tok::RBrace, 1),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            (',', _) => (Tok::Comma, 1),
            ('+', _) => (Tok::Plus, 1),
            ('-', _) => (Tok::Minus, 1),
            ('*', _) => (Tok::Star, 1),
            ('/', _) => (Tok::Slash, 1),
            _ => {
                return Err(LexError {
                    line: tl,
                    col: tc,
                    msg: format!("unexpected character '{}'", c),
                });
            }
        };
        i += len;
        col += len;
        out.push(Token {
            tok,
            line: tl,
            col: tc,
        });
    }

    out.push(Token {
        tok: Tok::Eof,
        line,
        col,
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn basic_tokens() {
        let k = kinds("set queue = \"bench\"");
        assert_eq!(
            k,
            vec![
                Tok::Ident("set".into()),
                Tok::Ident("queue".into()),
                Tok::Assign,
                Tok::Str("bench".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn comparison_ops() {
        let k = kinds("a >= 3 != b");
        assert_eq!(k[1], Tok::Ge);
        assert_eq!(k[3], Tok::Ne);
    }

    #[test]
    fn comments_and_lines() {
        let toks = lex("# hello\nfoo # trailing\n  bar").unwrap();
        assert_eq!(toks[0].line, 2);
        assert_eq!(toks[1].line, 3);
        assert_eq!(toks[1].col, 3);
    }

    #[test]
    fn unterminated_string() {
        let e = lex("note \"oops").unwrap_err();
        assert_eq!(e.line, 1);
        assert_eq!(e.col, 6);
    }

    #[test]
    fn string_escapes() {
        let k = kinds(r#""say \"hi\" \\ ok""#);
        assert_eq!(k[0], Tok::Str("say \"hi\" \\ ok".into()));
        assert!(lex(r#""bad \q""#).is_err());
    }

    #[test]
    fn bad_number() {
        let e = lex("x = 1.2.3").unwrap_err();
        assert!(e.msg.contains("bad number"));
    }

    #[test]
    fn numbers() {
        assert_eq!(kinds("12 3.5")[..2], [Tok::Num(12.0), Tok::Num(3.5)]);
    }
}
