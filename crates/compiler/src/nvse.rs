//! xNVSE extensions: `let`, `while`/`foreach`/`loop`, `call`, user-defined functions, and the
//! xNVSE expression format used by them and by commands with expression-style arguments.
//!
//! xNVSE expressions are postfix token streams: numbers as `B`/`I`/`L` (u8/u16/u32) or `Z`
//! (f64), strings `S` + u16 length + bytes, forms `R` / globals `G` + u16 reference index,
//! variables `V` + type + u16 reference index (0 = local) + u16 variable index, commands `X` +
//! u16 calling reference + u16 opcode + u16 argument length + arguments, and operators as their
//! one-byte type. See `docs/format-notes.md`.

use crate::env::FormKind;
use crate::lexer::Tok;
use crate::{len16, newline_at, push_u16, Compiler, LoopFrame, VarKind, R};
use geckcmp_tables::{Command, ParseKind};

/// Binary operators: (text, operator type, precedence, right-associative).
const BINARY: &[(&str, u8, u8, bool)] = &[
    (":=", 0, 2, true),
    // `if eval (iCount = GetItemCount X) > 0`: `=` assigns, as `:=` does
    ("=", 0, 2, true),
    ("<-", 26, 2, false),
    ("+=", 28, 2, true),
    ("*=", 29, 2, true),
    ("/=", 30, 2, true),
    ("-=", 32, 2, true),
    ("::", 36, 3, false),
    ("||", 1, 5, false),
    ("&&", 2, 7, false),
    (":", 3, 9, false),
    ("==", 4, 13, false),
    ("!=", 5, 13, false),
    (">", 6, 15, false),
    ("<", 7, 15, false),
    (">=", 8, 15, false),
    ("<=", 9, 15, false),
    ("|", 10, 16, false),
    ("&", 11, 17, false),
    ("<<", 12, 18, false),
    (">>", 13, 18, false),
    ("+", 14, 19, false),
    ("-", 15, 19, false),
    ("*", 16, 21, false),
    ("/", 17, 21, false),
    ("%", 18, 21, false),
    ("^", 19, 23, false),
    ("->", 35, 90, false),
];

/// Unary prefix operators: (text, operator type).
const UNARY: &[(&str, u8)] = &[
    ("-", 20),
    ("!", 21),
    ("$", 27),
    ("#", 33),
    ("*", 34),
    ("&", 37),
];

const OP_INDEX: u8 = 24; // `[`
const OP_DOT: u8 = 40; // `.`

/// Precedence above `:=`, `<-` and the compound assignments: one command argument.
const ARG_PREC: u8 = 3;

fn binary(tok: Option<&Tok>) -> Option<(u8, u8, bool)> {
    match tok {
        Some(Tok::Op(o)) => BINARY.iter().find(|b| b.0 == o).map(|b| (b.1, b.2, b.3)),
        _ => None,
    }
}

/// Does this token start an operand?
fn starts_operand(tok: Option<&Tok>) -> bool {
    match tok {
        Some(Tok::Ident(_) | Tok::Num(_) | Tok::Str(_)) => true,
        Some(Tok::Op(o)) => o == "(" || UNARY.iter().any(|u| u.0 == o),
        None => false,
    }
}

fn number(text: &str) -> R<Vec<u8>> {
    let v: f64 = match radix_literal(text) {
        Some(v) => v as f64,
        None => text.parse().map_err(|_| format!("bad number {text}"))?,
    };
    let mut out = Vec::new();
    if v.floor() != v || v < 0.0 || v > u32::MAX as f64 {
        out.push(b'Z');
        out.extend_from_slice(&v.to_le_bytes());
    } else if v < 256.0 {
        out.push(b'B');
        out.push(v as u8);
    } else if v < 65536.0 {
        out.push(b'I');
        push_u16(&mut out, v as u16);
    } else {
        out.push(b'L');
        out.extend_from_slice(&(v as u32).to_le_bytes());
    }
    Ok(out)
}

/// A number written in hex or binary (`0x1059`, `0b100`): its value.
pub(crate) fn radix_literal(text: &str) -> Option<u64> {
    let lower = text.to_ascii_lowercase();
    let (digits, radix) = match lower.strip_prefix("0x") {
        Some(d) => (d, 16),
        None => (lower.strip_prefix("0b")?, 2),
    };
    u64::from_str_radix(digits, radix).ok()
}

/// ForEachAlt's value and key arguments are variables (a `V` token alone), and the key is a
/// number or string variable, as xNVSE checks when it compiles them. `args` is the count, then
/// each argument with its length.
fn check_foreachalt(args: &[u8]) -> R<()> {
    let mut at = 1;
    for i in 0..args.first().copied().unwrap_or(0) as usize {
        let len = args
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
            .ok_or("ForEachAlt arguments end early")?;
        let arg = args.get(at + 2..at + len).unwrap_or_default();
        at += len;
        let (expected, ok) = match i {
            1 => ("Variable", arg.len() == 6 && arg[0] == b'V'),
            2 => (
                "StringVar or NumericVar",
                arg.len() == 6 && arg[0] == b'V' && arg[1] <= 2,
            ),
            _ => continue,
        };
        if !ok {
            return Err(format!(
                "Invalid expression for parameter {}. Expected {expected}.",
                i + 1
            ));
        }
    }
    Ok(())
}

/// Prefix an argument with its length (the length counts its own two bytes).
fn sized(arg: Vec<u8>) -> R<Vec<u8>> {
    let mut out = Vec::new();
    push_u16(&mut out, len16(arg.len() + 2)?);
    out.extend(arg);
    Ok(out)
}

impl Compiler<'_> {
    /// `let <expression>`: opcode 0x1539, version 1, expression length, tokens.
    pub(crate) fn let_statement(&mut self, t: &[Tok]) -> R<()> {
        self.check_let_target(t)?;
        let cmd = self.nvse_command("let")?;
        let mut pos = 0;
        let expr = self.nv_expr(t, &mut pos, 0)?;
        if pos != t.len() {
            return Err(format!("unexpected {} after let expression", t[pos].text()));
        }
        let mut p = vec![1];
        // the expression length counts its own two bytes
        push_u16(&mut p, len16(expr.len() + 2)?);
        p.extend(expr);
        self.emit(opcode(&cmd)?, &p)
    }

    /// A `let` assigns: its expression is `target := value` (or a compound assignment), and the
    /// target is a variable, a global, a `Quest.var` / `ref.var`, or an array element. xNVSE has
    /// refused a `let` with no assignment since some version; one an older version compiled
    /// (`let ref.PlaceAtMe Thing 1`) is recompiled with a warning when the record has bytecode.
    fn check_let_target(&mut self, t: &[Tok]) -> R<()> {
        let mut depth = 0i32;
        let at = t.iter().position(|tok| {
            let Tok::Op(o) = tok else { return false };
            match o.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
            depth == 0 && matches!(o.as_str(), ":=" | "=" | "+=" | "-=" | "*=" | "/=" | "^=")
        });
        let Some(at) = at else {
            if self.prior.code.is_empty() {
                return Err("let needs an assignment (`:=`)".into());
            }
            self.warn("let with no assignment: the expression is evaluated and discarded".into());
            return Ok(());
        };
        let target = &t[..at];
        let name_ok = |n: &str| {
            self.var(n).is_some() || self.form(n).is_some_and(|f| f.kind == FormKind::Global)
        };
        let ok = match target {
            [Tok::Ident(n)] => name_ok(n),
            [Tok::Ident(_), dot, Tok::Ident(_)] => dot.is_op("."),
            // an array element: `a[i]`, `a[i][j]`, `Q.a[i]`
            [Tok::Ident(_), rest @ ..] => {
                let rest = match rest {
                    [dot, Tok::Ident(_), more @ ..] if dot.is_op(".") => more,
                    _ => rest,
                };
                !rest.is_empty()
                    && rest.first().is_some_and(|x| x.is_op("["))
                    && rest.last().is_some_and(|x| x.is_op("]"))
            }
            _ => false,
        };
        if ok {
            return Ok(());
        }
        let text: Vec<&str> = target.iter().map(Tok::text).collect();
        Err(format!(
            "can't assign to `{}`: not a variable or array element",
            text.join(" ")
        ))
    }

    /// `while`/`foreach`: opcode, u32 jump target (patched at `loop`), version 1, expression.
    pub(crate) fn loop_start(&mut self, head: &str, t: &[Tok]) -> R<()> {
        // `foreach (array_var a <- ...)`: parentheses around it all write nothing
        let t = match t {
            [first, .., last]
                if first.is_op("(") && last.is_op(")") && matching_paren(t, 0)? == t.len() - 1 =>
            {
                &t[1..t.len() - 1]
            }
            _ => t,
        };
        let t = self.inline_declaration(t)?;
        let cmd = self.nvse_command(head)?;
        if head.eq_ignore_ascii_case("foreachalt") {
            // xNVSE's preprocessor, which checks loop structure before the GECK (or xNVSE at
            // runtime) compiles a GECK-syntax script, only knows while and foreach: it refuses
            // the `loop` after a ForEachAlt. Only xNVSE's newer compiler (`name X;` scripts)
            // writes ForEachAlt; the game runs it either way.
            self.info(
                concat!(
                    "ForEachAlt compiles here, but not in the GECK or through xNVSE's own ",
                    "GECK-syntax compiler (Hot Reload, CompileScript): their loop check doesn't ",
                    "know it. The game runs it."
                )
                .into(),
            );
        }
        let mut pos = 0;
        // the end-of-loop offset, filled in by `loop`
        let mut p = vec![0, 0, 0, 0];
        if head.eq_ignore_ascii_case("foreachalt") {
            // `ForEachAlt aSource vValue [vKey]`: xNVSE parses its arguments like any
            // command's (count, then each sized expression) and checks their types
            let args = self.expression_args(&cmd, t, &mut pos)?;
            check_foreachalt(&args)?;
            p.extend(args);
        } else {
            let expr = self.nv_expr(t, &mut pos, 0)?;
            p.push(1);
            // the expression length counts its own two bytes
            push_u16(&mut p, len16(expr.len() + 2)?);
            p.extend(expr);
        }
        if pos != t.len() {
            return Err(format!("unexpected {} after {head}", t[pos].text()));
        }
        self.loops.push(LoopFrame {
            field: self.out.code.len() + 4,
            ifs: self.ifs.len(),
            line: self.line,
            name: head.to_string(),
        });
        self.emit(opcode(&cmd)?, &p)
    }

    /// `loop`: closes the innermost while/foreach; its jump target is the offset after `loop`.
    pub(crate) fn loop_end(&mut self) -> R<()> {
        let cmd = self.nvse_command("loop")?;
        let frame = self.loops.last().ok_or("loop without while or foreach")?;
        // an `if` opened inside the loop must close inside it
        if let Some(f) = self.ifs[frame.ifs.min(self.ifs.len())..]
            .iter()
            .rev()
            .find(|f| !f.stray)
        {
            return Err(crate::mismatched(f.line));
        }
        self.emit(opcode(&cmd)?, &[])?;
        let field = self.loops.pop().map(|l| l.field).unwrap_or_default();
        let target = u32::try_from(self.out.code.len()).map_err(|e| e.to_string())?;
        self.out.code[field..field + 4].copy_from_slice(&target.to_le_bytes());
        Ok(())
    }

    /// `continue` / `break` inside a while or foreach loop: the bare command (the GECK writes no
    /// payload; the loop finds its own end when it runs).
    pub(crate) fn loop_jump(&mut self, head: &str, args: &[Tok]) -> R<()> {
        if self.loops.is_empty() {
            return Err(format!("{head} outside a loop"));
        }
        if !args.is_empty() {
            return Err(format!("{head} with a level is not supported yet"));
        }
        let cmd = self.nvse_command(head)?;
        self.emit(opcode(&cmd)?, &[])
    }

    /// `{params} => expr`, with `pos` just after the `{`: a function whose body sets its value
    /// to `expr`.
    fn arrow_function(&mut self, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        let open = *pos - 1;
        let close = (open..t.len())
            .find(|&i| t[i].is_op("}"))
            .ok_or("missing } in function parameters")?;
        if !t.get(close + 1).is_some_and(|x| x.is_op("=>")) {
            return Err("expected => after the function parameters".into());
        }
        *pos = close + 2;
        self.lambda(&t[open..=close], |c| {
            // the body is a whole expression, an assignment included (`{} => q.x = 1`)
            let expr = c.nv_expr(t, pos, 0)?;
            // `({} => a > 0, b > 2)`: xNVSE ends the body at the comma and drops the rest
            if open > 0 && t[open - 1].is_op("(") && t.get(*pos).is_some_and(|x| x.is_op(",")) {
                *pos = matching_paren(t, open - 1)?;
                c.warn("a comma ends the function's body: the rest up to `)` is ignored".into());
            }
            let cmd = c.nvse_command("SetFunctionValue")?;
            let mut p = vec![1];
            push_u16(&mut p, len16(expr.len() + 2)?);
            p.extend(expr);
            c.emit(opcode(&cmd)?, &p)
        })
    }

    /// `begin function {params}` ... `end` inside parentheses (`inner` is what lies between
    /// them): a function written out in full, one statement per line.
    fn inline_function(&mut self, inner: &[Tok]) -> R<Vec<u8>> {
        let mut lines = split_lines(inner);
        let (_, header) = lines.remove(0);
        let params = &header[2..];
        let (last_line, last) = lines.pop().unwrap_or_default();
        if !matches!(last, [Tok::Ident(w)] if w.eq_ignore_ascii_case("end")) {
            return Err("an inline function ends with `end)`".into());
        }
        let outer = self.line;
        let built = self.lambda(params, |c| {
            for (n, line) in lines {
                // errors report the line they are on (it stays set when one returns)
                c.line = n.unwrap_or(c.line);
                if !line.iter().all(|x| matches!(x, Tok::Op(_))) {
                    c.statement(line)?;
                }
            }
            c.line = last_line.unwrap_or(c.line);
            Ok(())
        })?;
        self.line = outer;
        Ok(built)
    }

    /// A function inside an expression: `F`, its length (u32), then a whole script of its own
    /// (`scn`, `Begin Function {params}`, the body, `End`). It shares the enclosing script's
    /// variables and references; its statements don't count toward the enclosing `if` jumps.
    fn lambda(&mut self, params: &[Tok], body: impl FnOnce(&mut Self) -> R<()>) -> R<Vec<u8>> {
        let code = std::mem::take(&mut self.out.code);
        let stmts = self.stmts;
        let blocks = std::mem::take(&mut self.blocks);
        let overrides = std::mem::take(&mut self.overrides);
        let ifs = std::mem::take(&mut self.ifs);
        let loops = std::mem::take(&mut self.loops);
        self.lambda_depth += 1;
        let in_nvse = std::mem::replace(&mut self.in_nvse, false);
        let scoped = self.scoped.len();
        let built = (|| -> R<()> {
            self.emit(0x1D, &[])?;
            let mut head = vec![Tok::Ident("Function".into())];
            head.extend_from_slice(params);
            self.begin(&head)?;
            body(self)?;
            self.statement(&[Tok::Ident("End".into())])
        })();
        self.lambda_depth -= 1;
        self.in_nvse = in_nvse;
        self.scoped.truncate(scoped);
        let inner = std::mem::replace(&mut self.out.code, code);
        self.stmts = stmts;
        self.blocks = blocks;
        self.overrides = overrides;
        self.ifs = ifs;
        self.loops = loops;
        built?;
        let mut out = vec![b'F'];
        out.extend_from_slice(
            &u32::try_from(inner.len())
                .map_err(|e| e.to_string())?
                .to_le_bytes(),
        );
        out.extend(inner);
        Ok(out)
    }

    fn nvse_command(&self, name: &str) -> R<Command> {
        self.env
            .command(name)
            .cloned()
            .ok_or_else(|| format!("{name} needs xNVSE (run `geckcmp extract --live`)"))
    }

    /// `Begin Function {a, b}`: version 1, parameter count, (variable index u16, xNVSE type)
    /// for each, then the script's local array variables (count, then each index): those
    /// declared before the `Begin`, with or without the array parameters depending on the
    /// xNVSE version. A function inside an expression lists none.
    pub(crate) fn function_params(&mut self, t: &[Tok]) -> R<Vec<u8>> {
        let mut names = Vec::new();
        // `{ref rActor, int iCount}`: a type before a name declares it, unless it already is
        let mut kind = None;
        for tok in t {
            match tok {
                Tok::Ident(n) if kind.is_none() && VarKind::from_keyword(n).is_some() => {
                    kind = VarKind::from_keyword(n);
                }
                Tok::Ident(n) => {
                    if let Some(k) = kind.take() {
                        if self.var(n).is_none() {
                            self.declare_as(n, k, k.nvse_type())?;
                        }
                    }
                    names.push(n.clone());
                }
                Tok::Op(o) if o == "{" || o == "}" || o == "," => {}
                other => {
                    return Err(format!(
                        "unexpected {} in function parameters",
                        other.text()
                    ))
                }
            }
        }
        let mut p = vec![1, u8::try_from(names.len()).map_err(|e| e.to_string())?];
        for n in names {
            let v = self
                .var(&n)
                .ok_or_else(|| format!("function parameter {n} is not declared"))?;
            push_u16(&mut p, len16(v.index as usize)?);
            p.push(v.kind.nvse_type());
        }
        // xNVSE versions differ on which they list (newer ones list array parameters too), so
        // keep what the record has, as long as each is still an array variable
        let arrays: Vec<u32> = if self.lambda_depth == 0 {
            prior_function_arrays(&self.prior.code)
                .into_iter()
                .filter(|&i| {
                    self.out
                        .vars
                        .iter()
                        .any(|v| v.index == i && v.kind == VarKind::Array)
                })
                .collect()
        } else {
            Vec::new()
        };
        p.push(u8::try_from(arrays.len()).map_err(|e| e.to_string())?);
        for i in arrays {
            push_u16(&mut p, len16(i as usize)?);
        }
        Ok(p)
    }

    /// Precedence climbing over xNVSE operators; output is postfix.
    pub(crate) fn nv_expr(&mut self, t: &[Tok], pos: &mut usize, min: u8) -> R<Vec<u8>> {
        let was = std::mem::replace(&mut self.in_nvse, true);
        let r = self.nest(|c| c.nv_expr_at(t, pos, min));
        self.in_nvse = was;
        r
    }

    fn nv_unary(&mut self, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        self.nest(|c| c.nv_unary_at(t, pos))
    }

    fn nv_expr_at(&mut self, t: &[Tok], pos: &mut usize, min: u8) -> R<Vec<u8>> {
        let mut out = self.nv_unary(t, pos)?;
        while let Some((op, prec, right)) = binary(t.get(*pos)) {
            if prec < min {
                break;
            }
            *pos += 1;
            let rhs = self.nv_expr(t, pos, if right { prec } else { prec + 1 })?;
            out.extend(rhs);
            out.push(op);
        }
        Ok(out)
    }

    fn nv_unary_at(&mut self, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        if let Some(Tok::Op(o)) = t.get(*pos) {
            if let Some(u) = UNARY.iter().find(|u| u.0 == o) {
                *pos += 1;
                let mut out = self.nv_unary(t, pos)?;
                out.push(u.1);
                return Ok(out);
            }
        }
        let mut out = self.nv_primary(t, pos)?;
        loop {
            if t.get(*pos).is_some_and(|x| x.is_op("[")) {
                // postfix indexing: a[b]
                *pos += 1;
                out.extend(self.nv_expr(t, pos, 0)?);
                if !t.get(*pos).is_some_and(|x| x.is_op("]")) {
                    return Err("missing ]".into());
                }
                *pos += 1;
                out.push(OP_INDEX);
            } else if t.get(*pos).is_some_and(|x| x.is_op(".")) {
                // a command called on the value just computed: GetSelf.GetBaseObject
                let member = t.get(*pos + 1).and_then(Tok::ident).unwrap_or_default();
                let Some(cmd) = self.env.command(member).cloned() else {
                    break;
                };
                *pos += 2;
                out.extend(self.nv_stack_call(&cmd, t, pos)?);
            } else {
                break;
            }
        }
        Ok(out)
    }

    fn nv_var(&self, kind: VarKind, reference: u16, index: u32) -> R<Vec<u8>> {
        let mut out = vec![b'V', kind.nvse_type()];
        push_u16(&mut out, reference);
        push_u16(&mut out, len16(index as usize)?);
        Ok(out)
    }

    fn nv_primary(&mut self, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        let tok = t.get(*pos).ok_or("expression ends early")?.clone();
        *pos += 1;
        match &tok {
            Tok::Num(n) => number(n),
            // `0x1059`, `0b100` lex as names; they are numbers
            Tok::Ident(n) if radix_literal(n).is_some() && self.var(n).is_none() => number(n),
            Tok::Str(s) => {
                // as in format strings, %r is a newline and %q a quote
                let s = s.replace("%r", "\n").replace("%q", "\"");
                let mut out = vec![b'S'];
                push_u16(&mut out, len16(s.len())?);
                out.extend(s.bytes());
                Ok(out)
            }
            Tok::Op(o) if o == "(" && starts_inline_function(t, *pos) => {
                let close = matching_paren(t, *pos - 1)?;
                let out = self.inline_function(&t[*pos..close])?;
                *pos = close + 1;
                Ok(out)
            }
            Tok::Op(o) if o == "{" => self.arrow_function(t, pos),
            Tok::Op(o) if o == "(" => {
                let open = *pos - 1;
                let out = self.nv_expr(t, pos, 0)?;
                // `(Sv_Construct (a) (b), (c))`: the arguments end at the comma, and xNVSE
                // drops what follows it up to the parenthesis
                if t.get(*pos).is_some_and(|x| x.is_op(",")) {
                    *pos = matching_paren(t, open)?;
                    self.warn("a comma ends the arguments: the rest up to `)` is ignored".into());
                }
                if !t.get(*pos).is_some_and(|x| x.is_op(")")) {
                    return Err("missing )".into());
                }
                *pos += 1;
                Ok(out)
            }
            Tok::Ident(name) => {
                let is_object = self.var(name).is_some() || self.form(name).is_some();
                if !is_object {
                    if let Some(cmd) = self.env.command(name).cloned() {
                        // a command; a following `.Cmd` is handled as a call on its result
                        return self.nv_call(&cmd, 0, t, pos);
                    }
                }
                if t.get(*pos).is_some_and(|x| x.is_op(".")) {
                    let member = t
                        .get(*pos + 1)
                        .and_then(Tok::ident)
                        .ok_or("expected a name after .")?
                        .to_string();
                    *pos += 2;
                    if let Some(cmd) = self.env.command(&member).cloned() {
                        let r = self.caller(name)?;
                        return self.nv_call(&cmd, r, t, pos);
                    }
                    let (r, v) = self.remote(name, &member)?;
                    return self.nv_var(v.kind, r, v.index);
                }
                if let Some(v) = self.var(name).cloned() {
                    return self.nv_var(v.kind, 0, v.index);
                }
                if let Some(cmd) = self.env.command(name).cloned() {
                    return self.nv_call(&cmd, 0, t, pos);
                }
                if let Some(f) = self.form(name) {
                    // like vanilla `Z`, a bare form takes the last of duplicate list entries
                    let r = self.form_ref(name, f.form_id, f.kind != FormKind::Global)?;
                    let mut out = vec![if f.kind == FormKind::Global {
                        b'G'
                    } else {
                        b'R'
                    }];
                    push_u16(&mut out, r);
                    return Ok(out);
                }
                Err(format!("unknown name {name}"))
            }
            other => Err(format!("unexpected {} in expression", other.text())),
        }
    }

    /// A command inside an xNVSE expression: `X` + calling reference + opcode + arguments.
    fn nv_call(&mut self, cmd: &Command, reference: u16, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        let args = self.command_args_at(cmd, t, pos, true)?;
        let mut out = vec![b'X'];
        push_u16(&mut out, reference);
        push_u16(&mut out, opcode(cmd)?);
        // the argument length counts its own two bytes
        push_u16(&mut out, len16(args.len() + 2)?);
        out.extend(args);
        Ok(out)
    }

    /// `a.Cmd` where `a` is a value on the stack: `x` + calling reference 0 + opcode + arguments,
    /// then the dot operator.
    fn nv_stack_call(&mut self, cmd: &Command, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        let mut out = self.nv_call(cmd, 0, t, pos)?;
        out[0] = b'x';
        out.push(OP_DOT);
        Ok(out)
    }

    /// Compile a command's arguments starting at `pos`, consuming what they use. `nvse` says
    /// whether the surrounding expression is an xNVSE one (where `,` `)` `]` end arguments).
    pub(crate) fn command_args_at(
        &mut self,
        cmd: &Command,
        t: &[Tok],
        pos: &mut usize,
        nvse: bool,
    ) -> R<Vec<u8>> {
        // `ListGetNthForm, List, iPos`: a comma may follow the command, as it may each argument
        if nvse && t.get(*pos).is_some_and(|x| x.is_op(",")) {
            *pos += 1;
        }
        match &cmd.parse {
            ParseKind::Expression => self.expression_args(cmd, t, pos),
            ParseKind::Special(s) if s.eq_ignore_ascii_case("call") => self.call_args(t, pos),
            // `eval x && (let s += "+")`: a let inside an expression is a call to it, with the
            // same arguments as the statement (version 1, the sized expression)
            ParseKind::Special(s) if s.eq_ignore_ascii_case("let") => {
                let expr = self.nv_expr(t, pos, 0)?;
                let mut a = vec![1];
                a.extend(sized(expr)?);
                Ok(a)
            }
            // in a `_` block (xNVSE's compiler override) a command's arguments are xNVSE
            // expressions: FFFF, then the count and each sized expression
            _ if nvse && self.overridden(cmd) => self.override_args(cmd, t, pos),
            _ => {
                // standard arguments: one token each (or obj.var), up to the parameter count
                let mut flat: Vec<Tok> = Vec::new();
                let mut n = 0;
                while n < cmd.params.len() {
                    match t.get(*pos) {
                        Some(Tok::Ident(_)) if t.get(*pos + 1).is_some_and(|x| x.is_op(".")) => {
                            flat.extend_from_slice(&t[*pos..(*pos + 3).min(t.len())]);
                            *pos += 3;
                        }
                        Some(Tok::Ident(_) | Tok::Num(_) | Tok::Str(_)) => {
                            flat.push(t[*pos].clone());
                            *pos += 1;
                        }
                        Some(Tok::Op(o)) if o == "(" => {
                            let end = matching_paren(t, *pos)?;
                            flat.extend_from_slice(&t[*pos..=end]);
                            *pos = end + 1;
                            // a comma after a parenthesized argument ends the arguments
                            if t.get(*pos).is_some_and(|x| x.is_op(",")) {
                                flat.push(Tok::Op(",".into()));
                                break;
                            }
                        }
                        Some(Tok::Op(o))
                            if o == "-" && matches!(t.get(*pos + 1), Some(Tok::Num(_))) =>
                        {
                            flat.extend_from_slice(&t[*pos..*pos + 2]);
                            *pos += 2;
                        }
                        // `$sWeapon`: a string variable's text
                        Some(Tok::Op(o))
                            if o == "$" && matches!(t.get(*pos + 1), Some(Tok::Ident(_))) =>
                        {
                            flat.extend_from_slice(&t[*pos..*pos + 2]);
                            *pos += 2;
                        }
                        // `$(expr)`: the GECK takes the `$` as a one-character argument of its
                        // own, and the parentheses as the next one
                        Some(Tok::Op(o)) if o == "$" => {
                            flat.push(Tok::Str("$".into()));
                            *pos += 1;
                        }
                        _ => break,
                    }
                    n += 1;
                    if nvse && t.get(*pos).is_some_and(|x| x.is_op(",")) {
                        *pos += 1;
                    }
                    flat.push(Tok::Op(",".into()));
                }
                if nvse && cmd.params.is_empty() {
                    // inside xNVSE expressions the count is written even with no parameters
                    return Ok(vec![0, 0]);
                }
                self.arguments(cmd, &flat)
            }
        }
    }

    /// Inside a `_` block (xNVSE's compiler override), does `cmd` take its arguments as
    /// xNVSE expressions?
    pub(crate) fn overridden(&self, cmd: &Command) -> bool {
        self.overrides.last() == Some(&true)
            && !cmd.params.is_empty()
            && matches!(cmd.parse, ParseKind::Vanilla | ParseKind::Nvse)
    }

    /// Compiler-override arguments: FFFF, then the count and each sized xNVSE expression.
    pub(crate) fn override_args(
        &mut self,
        cmd: &Command,
        t: &[Tok],
        pos: &mut usize,
    ) -> R<Vec<u8>> {
        let mut out = vec![0xFF, 0xFF];
        out.extend(self.expression_args(cmd, t, pos)?);
        Ok(out)
    }

    /// Expression-style arguments: u8 count, then each argument as a sized xNVSE expression.
    pub(crate) fn expression_args(
        &mut self,
        cmd: &Command,
        t: &[Tok],
        pos: &mut usize,
    ) -> R<Vec<u8>> {
        let mut args = Vec::new();
        // `eval iTemp = iTemp * 2`, `if eval n := ListGetCount L`: eval's one argument is a
        // whole expression, assignments included
        let prec = if cmd.name.eq_ignore_ascii_case("eval") {
            0
        } else {
            ARG_PREC
        };
        while args.len() < cmd.params.len() && starts_operand(t.get(*pos)) {
            args.push(sized(self.nv_expr(t, pos, prec)?)?);
            if t.get(*pos).is_some_and(|x| x.is_op(",")) {
                *pos += 1;
            }
        }
        crate::missing_argument(cmd, args.len())?;
        let mut out = vec![u8::try_from(args.len()).map_err(|e| e.to_string())?];
        for a in args {
            out.extend(a);
        }
        Ok(out)
    }

    /// `call Fn a b`: one sized argument (the function), then u8 count + sized arguments.
    fn call_args(&mut self, t: &[Tok], pos: &mut usize) -> R<Vec<u8>> {
        let func = sized(self.nv_expr(t, pos, ARG_PREC)?)?;
        // `Call Fn, 20, 20`: a comma may follow the function as well as each argument
        if t.get(*pos).is_some_and(|x| x.is_op(",")) {
            *pos += 1;
        }
        let mut args = Vec::new();
        while starts_operand(t.get(*pos)) {
            args.push(sized(self.nv_expr(t, pos, ARG_PREC)?)?);
            if t.get(*pos).is_some_and(|x| x.is_op(",")) {
                *pos += 1;
            }
        }
        let mut out = vec![1];
        out.extend(func);
        out.push(u8::try_from(args.len()).map_err(|e| e.to_string())?);
        for a in args {
            out.extend(a);
        }
        Ok(out)
    }
}

/// The local array variables listed in the first `Begin Function` header of `code`.
fn prior_function_arrays(code: &[u8]) -> Vec<u32> {
    let Some(head) = crate::verify::statements(code)
        .into_iter()
        .find(|s| s.len() >= 12 && s[0..2] == [0x10, 0] && s[4..6] == [0x0D, 0])
    else {
        return Vec::new();
    };
    // event (2), block length (4), version (1), count, (index u16, type u8) per parameter
    let p = &head[4..];
    let Some(&count) = p.get(7) else {
        return Vec::new();
    };
    let at = 8 + 3 * count as usize;
    let Some(&arrays) = p.get(at) else {
        return Vec::new();
    };
    (0..arrays as usize)
        .filter_map(|k| {
            let o = at + 1 + 2 * k;
            Some(u32::from(u16::from_le_bytes([*p.get(o)?, *p.get(o + 1)?])))
        })
        .collect()
}

/// Does `(` at `pos - 1` open an inline function (`(begin function {...}`)?
fn starts_inline_function(t: &[Tok], pos: usize) -> bool {
    matches!(
        (t.get(pos), t.get(pos + 1)),
        (Some(Tok::Ident(b)), Some(Tok::Ident(f)))
            if b.eq_ignore_ascii_case("begin") && f.eq_ignore_ascii_case("function")
    )
}

/// The lines of a statement that spans several, split at NEWLINE tokens outside parentheses
/// (lines of a function nested further in stay together), each with its line number (None
/// for the first, which starts where the statement does).
fn split_lines(t: &[Tok]) -> Vec<(Option<usize>, &[Tok])> {
    let mut lines = Vec::new();
    let (mut depth, mut start, mut line) = (0i32, 0, None);
    for (i, tok) in t.iter().enumerate() {
        if tok.is_op("(") {
            depth += 1;
        } else if tok.is_op(")") {
            depth -= 1;
        } else if let Some(n) = newline_at(tok).filter(|_| depth == 0) {
            lines.push((line, &t[start..i]));
            start = i + 1;
            line = Some(n);
        }
    }
    lines.push((line, &t[start..]));
    lines.retain(|l| !l.1.is_empty());
    lines
}

fn opcode(cmd: &Command) -> R<u16> {
    u16::try_from(cmd.opcode).map_err(|e| e.to_string())
}

/// Index of the `)` matching the `(` at `open`.
pub(crate) fn matching_paren(t: &[Tok], open: usize) -> R<usize> {
    let mut depth = 0;
    for (i, tok) in t.iter().enumerate().skip(open) {
        if tok.is_op("(") {
            depth += 1;
        } else if tok.is_op(")") {
            depth -= 1;
            if depth == 0 {
                return Ok(i);
            }
        }
    }
    Err("missing )".into())
}
