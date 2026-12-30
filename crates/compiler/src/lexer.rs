//! Tokenizer for one line of GECK script.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    /// Identifier (may start with a digit, e.g. `87bEntranceRef`).
    Ident(String),
    /// Number exactly as written (`2`, `2.0`, `.5`).
    Num(String),
    /// Quoted string, without the quotes.
    Str(String),
    /// Operator or punctuation: `== != <= >= && || < > + - * / % ( ) [ ] { } , . := :`
    Op(String),
}

impl Tok {
    pub fn is_op(&self, s: &str) -> bool {
        matches!(self, Tok::Op(o) if o == s)
    }

    pub fn ident(&self) -> Option<&str> {
        match self {
            Tok::Ident(s) => Some(s),
            _ => None,
        }
    }

    /// The token's source text.
    pub fn text(&self) -> &str {
        match self {
            Tok::Ident(s) | Tok::Num(s) | Tok::Str(s) | Tok::Op(s) => s,
        }
    }
}

/// Strip a `;` comment, ignoring semicolons inside quotes.
pub fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            ';' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '\'' || (c as u32) >= 0x80
}

pub fn tokenize(line: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = strip_comment(line).chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '"' {
            let start = i + 1;
            let mut j = start;
            while j < chars.len() && chars[j] != '"' {
                j += 1;
            }
            if j == chars.len() {
                return Err("Syntax Error. Mismatched quotes.".into());
            }
            toks.push(Tok::Str(chars[start..j].iter().collect()));
            i = (j + 1).min(chars.len());
            continue;
        }
        // numbers: digits [. digits] or . digits, unless letters follow (then it is an ident)
        let dot_ident = c == '.' && {
            // `.1stFloorAlarm`: a member whose name starts with digits
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            j > i + 1 && j < chars.len() && chars[j].is_ascii_alphabetic()
        };
        if !dot_ident
            && (c.is_ascii_digit()
                || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())))
        {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j < chars.len()
                && chars[j] == '.'
                && chars.get(j + 1).is_none_or(|d| !d.is_ascii_alphabetic())
            {
                j += 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
            }
            if j < chars.len() && is_ident_char(chars[j]) && !chars[i..j].contains(&'.') {
                // e.g. 1NoMusic: an identifier that starts with digits
                while j < chars.len() && is_ident_char(chars[j]) {
                    j += 1;
                }
                toks.push(Tok::Ident(chars[i..j].iter().collect()));
            } else {
                toks.push(Tok::Num(chars[i..j].iter().collect()));
            }
            i = j;
            continue;
        }
        if is_ident_char(c) {
            let mut j = i;
            while j < chars.len() && is_ident_char(chars[j]) {
                j += 1;
            }
            toks.push(Tok::Ident(chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if [
            "==", "!=", "<=", ">=", "&&", "||", ":=", "+=", "-=", "*=", "/=", "<<", ">>", "::",
            "<-", "->", "=>",
        ]
        .contains(&two.as_str())
        {
            toks.push(Tok::Op(two));
            i += 2;
            continue;
        }
        // a backtick is punctuation too: a line of them is ignored like `------`
        if "<>+-*/%()[]{},.:!&|^$#@=`".contains(c) {
            toks.push(Tok::Op(c.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("unexpected character {c:?}"));
    }
    Ok(toks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(line: &str) -> Vec<String> {
        tokenize(line)
            .unwrap()
            .iter()
            .map(|t| t.text().to_string())
            .collect()
    }

    #[test]
    fn basics() {
        assert_eq!(
            texts("if VFSOrrisREF.hired == 1 && x != 2.0 ; note"),
            [
                "if",
                "VFSOrrisREF",
                ".",
                "hired",
                "==",
                "1",
                "&&",
                "x",
                "!=",
                "2.0"
            ]
        );
        assert_eq!(texts("PlayMusic 1NoMusic"), ["PlayMusic", "1NoMusic"]);
        assert_eq!(texts("set x to .5"), ["set", "x", "to", ".5"]);
        assert_eq!(
            tokenize(r#"PlayIdle "a; b""#).unwrap()[1],
            Tok::Str("a; b".into())
        );
    }
}
