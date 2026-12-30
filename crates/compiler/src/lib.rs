//! GECK-syntax script compiler.
//!
//! `compile` turns script source into the pieces of a script record: the bytecode (SCDA), the
//! local variables (SLSD/SCVR) and the reference list (SCRO/SCRV). Variable indices come from the
//! record being replaced, as in the GECK. See `docs/format-notes.md` for the encoding.

pub mod embedded;
pub mod env;
pub mod lexer;
mod nvse;
mod paramtypes;
pub mod verify;
pub mod write;

use env::{Env, FormKind};
use geckcmp_tables::{Command, ParseKind};
use lexer::{tokenize, Tok};

/// The actor-base parameter type (SetEssential): a placed reference given for it
/// stands for its base object.
const PARAM_ACTOR_BASE: u32 = 0x19;

/// The player's base object, the NPC_ behind the hardcoded player reference.
const PLAYER_BASE: u32 = 0x7;

/// Where an argument goes, for checking a form's type against its parameter: the command, the
/// parameter's number (from 1) and its label.
#[derive(Clone, Copy)]
struct ArgSlot<'c> {
    cmd: &'c str,
    index: usize,
    label: &'c str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    Int,
    Float,
    Ref,
    /// xNVSE `array_var`
    Array,
    /// xNVSE `string_var`
    String,
}

impl VarKind {
    /// The xNVSE variable type (in `V` tokens and function parameter lists).
    pub fn nvse_type(self) -> u8 {
        match self {
            VarKind::Float => 0,
            VarKind::Int => 1,
            VarKind::String => 2,
            VarKind::Array => 3,
            VarKind::Ref => 4,
        }
    }

    /// The kind a declaration keyword introduces.
    pub fn from_keyword(word: &str) -> Option<Self> {
        Some(match word.to_ascii_lowercase().as_str() {
            "short" | "int" | "long" => VarKind::Int,
            "float" => VarKind::Float,
            "ref" | "reference" => VarKind::Ref,
            "array_var" => VarKind::Array,
            "string_var" => VarKind::String,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    pub index: u32,
    pub kind: VarKind,
    /// The type byte stored with the variable (SLSD byte 16). A classic declaration
    /// (`short x`) stores 1 for an integer and 0 otherwise; xNVSE's newer declarations
    /// (`let array_var a := ...`, typed function parameters) store the xNVSE type.
    pub type_byte: u8,
}

impl Var {
    /// The letter a variable is written with in vanilla expressions and arguments: `f` when
    /// its stored type byte is 0 (a float, or a classically declared ref or array), `s`
    /// otherwise (integers, string variables, newer declarations).
    pub fn code(&self) -> u8 {
        if self.type_byte == 0 {
            b'f'
        } else {
            b's'
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefEntry {
    /// A form, by FormID in the plugin's index space (SCRO).
    Form(u32),
    /// A local reference variable, by variable index (SCRV).
    Var(u32),
}

/// What the record being replaced already holds: variable indices are kept by name.
#[derive(Clone, Debug, Default)]
pub struct Prior {
    /// (name, index, type byte) of each variable.
    pub vars: Vec<(String, u32, u8)>,
    /// The record's highest variable index (SCHR), so new variables never reuse an old one.
    pub last_index: u32,
    /// The record's reference list (SCRO/SCRV), kept in order; new references are appended.
    pub refs: Vec<RefEntry>,
    /// The record's compiled code (SCDA), if any. When the list holds a form twice, it shows
    /// which entry each spelling used (see `compile`).
    pub code: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Compiled {
    pub code: Vec<u8>,
    pub vars: Vec<Var>,
    pub refs: Vec<RefEntry>,
    /// Highest variable index in use (or ever used: the GECK never lowers it).
    pub last_index: u32,
    /// How many references kept from the prior list are no longer used by the code.
    pub unused_refs: usize,
    /// Things the GECK accepts but that are almost certainly mistakes in new source (an operand
    /// with no operator before it, a `*` that ends a command's arguments...): (line, message).
    /// They compile as the GECK compiles them; a caller compiling a source file shows them.
    pub warnings: Vec<(usize, String)>,
    /// Things worth knowing about the source that are neither errors nor likely mistakes
    /// (`ForEachAlt` compiles here but not in the GECK): (line, message). A caller compiling a
    /// source file shows them.
    pub info: Vec<(usize, String)>,
}

/// What kind of script is compiled.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// A result script (a dialogue line's, a quest stage's, a terminal menu item's): statements
    /// only, with no `scn` line and no Begin block. Otherwise a script record, which must start
    /// with `scn` and keep every command inside a Begin block.
    pub result_script: bool,
}

#[derive(Debug)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

type R<T> = Result<T, String>;

struct IfFrame {
    /// Offset of the jump-count field to patch.
    jump_at: usize,
    /// Statement number of the branch statement.
    stmt: usize,
    /// Line of the `if` that opened the block (for error messages).
    line: usize,
    /// Opened by an `else` or `elseif` with no `if` open, which the GECK compiles: it is not
    /// checked for a matching `endif`.
    stray: bool,
}

/// An open while/foreach loop.
struct LoopFrame {
    /// Offset of the jump field to patch at `loop`.
    field: usize,
    /// How many `if` blocks were open when the loop started.
    ifs: usize,
    line: usize,
    /// `while` or `foreach`, as written.
    name: String,
}

/// How deeply expressions may nest (parentheses, unary operators, functions inside
/// expressions). Far deeper than any real script; it keeps the compiler off the end of its
/// stack.
const MAX_DEPTH: usize = 256;

struct Compiler<'a> {
    env: &'a dyn Env,
    out: Compiled,
    prior: &'a Prior,
    next_index: u32,
    stmts: usize,
    /// Open Begin blocks: (offset of the block length field, offset just after Begin, line).
    blocks: Vec<(usize, usize, usize)>,
    ifs: Vec<IfFrame>,
    /// Open while/foreach loops.
    loops: Vec<LoopFrame>,
    /// Reference entries the code actually uses.
    used: std::collections::HashSet<RefEntry>,
    /// Which copy (0-based) a spelling takes when its form is in the list more than once.
    choice: &'a HashMap<String, usize>,
    /// Spellings that named a form held more than once, with how many copies it has.
    spellings: Vec<(String, usize)>,
    /// How many functions-inside-expressions (lambdas) we're compiling into.
    lambda_depth: usize,
    /// Variables declared again inside the lambdas being compiled.
    scoped: Vec<Var>,
    /// For each open block, whether it is a `_` block (xNVSE's compiler override).
    overrides: Vec<bool>,
    opts: Options,
    /// The line being compiled (within a statement that spans several, the current one).
    line: usize,
    /// Has the script's `scn` line been seen?
    named: bool,
    /// Has any statement been compiled yet?
    started: bool,
    /// How deeply the expression being compiled nests.
    depth: usize,
    /// Inside an xNVSE expression (not counting a lambda's own statements)? xNVSE's parser
    /// labels the references it adds apart from the GECK's (see `form_ref`).
    in_nvse: bool,
}

use std::collections::HashMap;

/// Compile `source`, keeping what `prior` holds.
///
/// The GECK labels each reference-list entry with the spelling that created it (`player` and
/// `PlayerREF` are both the player, but can be separate entries) and looks names up by that
/// label. Labels are not saved, so when a form is held more than once, the choice that
/// reproduces the record's existing code (`prior.code`) is taken: those are the labels the
/// GECK had in memory when it last compiled the record. Without one, a fixed rule is used.
pub fn compile(source: &str, env: &dyn Env, prior: &Prior) -> Result<Compiled, Error> {
    compile_with(source, env, prior, &Options::default())
}

/// `compile`, for a script of the kind `opts` describes.
pub fn compile_with(
    source: &str,
    env: &dyn Env,
    prior: &Prior,
    opts: &Options,
) -> Result<Compiled, Error> {
    // some tools store the source with a terminator; the text ends there
    let source = source.split('\0').next().unwrap_or_default();
    let env = &env::Versioned::new(env, &prior.code);
    let none = HashMap::new();
    let (first, spellings) = compile_once(source, env, prior, &none, opts)?;
    if prior.code.is_empty() || first.code == prior.code || spellings.is_empty() {
        return Ok(first);
    }
    let score = |code: &[u8]| verify::shared_statements(code, &prior.code);
    let mut best = (score(&first.code), first);
    // every assignment of spelling -> copy, up to a sane number of combinations
    let combos: usize = spellings.iter().map(|s| s.1).product();
    for n in 0..combos.min(256) {
        let mut rest = n;
        let mut choice = HashMap::new();
        for (name, copies) in &spellings {
            choice.insert(name.clone(), rest % copies);
            rest /= copies;
        }
        let Ok((out, _)) = compile_once(source, env, prior, &choice, opts) else {
            continue;
        };
        if out.code == prior.code {
            return Ok(out);
        }
        let sc = score(&out.code);
        if sc > best.0 {
            best = (sc, out);
        }
    }
    Ok(best.1)
}

fn compile_once(
    source: &str,
    env: &dyn Env,
    prior: &Prior,
    choice: &HashMap<String, usize>,
    opts: &Options,
) -> Result<(Compiled, Vec<(String, usize)>), Error> {
    let mut c = Compiler {
        env,
        out: Compiled {
            refs: prior.refs.clone(),
            ..Default::default()
        },
        prior,
        next_index: prior
            .vars
            .iter()
            .map(|v| v.1)
            .max()
            .unwrap_or(0)
            .max(prior.last_index)
            + 1,
        stmts: 0,
        blocks: Vec::new(),
        ifs: Vec::new(),
        loops: Vec::new(),
        used: Default::default(),
        choice,
        spellings: Vec::new(),
        lambda_depth: 0,
        scoped: Vec::new(),
        overrides: Vec::new(),
        opts: *opts,
        line: 0,
        named: false,
        started: false,
        depth: 0,
        in_nvse: false,
    };
    // a statement with an unclosed `(` goes on over the next lines (an inline
    // `(begin function {} ... end)`); the lines are kept apart by NEWLINE tokens
    let mut pending: Vec<Tok> = Vec::new();
    let mut first_line = 0;
    for (n, line) in source.lines().enumerate() {
        let toks = tokenize(line).map_err(|m| Error {
            line: n + 1,
            message: escape(&m),
        })?;
        if pending.is_empty() {
            if toks.iter().all(|t| matches!(t, Tok::Op(_))) {
                continue;
            }
            first_line = n + 1;
        } else {
            pending.push(newline_tok(n + 1));
        }
        pending.extend(toks);
        if paren_depth(&pending) > 0 {
            continue;
        }
        let toks = std::mem::take(&mut pending);
        c.line = first_line;
        c.depth = 0;
        c.statement(&toks).map_err(|m| Error {
            line: c.line,
            message: escape(&m),
        })?;
    }
    if !pending.is_empty() {
        return Err(Error {
            line: first_line,
            message: "missing )".into(),
        });
    }
    c.finish().map_err(|(line, m)| Error {
        line,
        message: escape(&m),
    })?;
    c.out.last_index = c
        .out
        .vars
        .iter()
        .map(|v| v.index)
        .max()
        .unwrap_or(0)
        .max(prior.last_index);
    c.out.unused_refs = c.out.refs.len() - c.used.len();
    Ok((c.out, c.spellings))
}

/// Separates the lines of a statement that spans several (inside an inline function): an
/// operator token of a newline and the number of the line that follows it.
pub(crate) const NEWLINE: char = '\n';

fn newline_tok(line: usize) -> Tok {
    Tok::Op(format!("{NEWLINE}{line}"))
}

/// The line a NEWLINE token starts, if `t` is one.
pub(crate) fn newline_at(t: &Tok) -> Option<usize> {
    match t {
        Tok::Op(o) => o.strip_prefix(NEWLINE)?.parse().ok(),
        _ => None,
    }
}

/// How many `(` are still open at the end of `t` (a quoted `"("` is text, not a parenthesis).
fn paren_depth(t: &[Tok]) -> i32 {
    t.iter()
        .map(|x| match x {
            Tok::Op(o) if o == "(" => 1,
            Tok::Op(o) if o == ")" => -1,
            _ => 0,
        })
        .sum()
}

/// A message with control characters (a newline in a string) written as escapes, so it
/// stays on one line. A line break between the lines of a statement (a NEWLINE token, which
/// carries the next line's number) reads "end of line".
fn escape(m: &str) -> String {
    let mut out = String::new();
    let mut chars = m.chars().peekable();
    while let Some(c) = chars.next() {
        if c == NEWLINE && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.next_if(char::is_ascii_digit).is_some() {}
            out.push_str("end of line");
        } else if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

fn push_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn len16(n: usize) -> R<u16> {
    u16::try_from(n).map_err(|_| "statement too long".to_string())
}

impl Compiler<'_> {
    fn emit(&mut self, opcode: u16, payload: &[u8]) -> R<()> {
        push_u16(&mut self.out.code, opcode);
        push_u16(&mut self.out.code, len16(payload.len())?);
        self.out.code.extend_from_slice(payload);
        self.stmts += 1;
        Ok(())
    }

    fn var(&self, name: &str) -> Option<&Var> {
        self.out
            .vars
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
    }

    fn declare(&mut self, name: &str, kind: VarKind) -> R<()> {
        // a classic declaration stores 1 for the kinds xNVSE keeps as integers (a string
        // variable holds a string's ID), 0 for the rest
        self.declare_as(
            name,
            kind,
            u8::from(matches!(kind, VarKind::Int | VarKind::String)),
        )
    }

    fn declare_as(&mut self, name: &str, kind: VarKind, type_byte: u8) -> R<()> {
        // a ref declaration writes no bytecode but counts as a statement for if/else jumps
        // (short/long/float declarations do not)
        if kind == VarKind::Ref {
            self.stmts += 1;
        }
        if let Some(v) = self.var(name).cloned() {
            if self.lambda_depth > 0
                && !self
                    .scoped
                    .iter()
                    .any(|s| s.name.eq_ignore_ascii_case(name))
            {
                // newer compilers give a lambda's own declaration a variable of its own (the
                // code still reads the first one)
                let taken = |i: u32| self.out.vars.iter().any(|o| o.index == i);
                let index = match self
                    .prior
                    .vars
                    .iter()
                    .find(|p| p.0.eq_ignore_ascii_case(name) && !taken(p.1))
                {
                    Some(p) => p.1,
                    None => {
                        self.next_index += 1;
                        self.next_index - 1
                    }
                };
                let var = Var {
                    name: name.to_string(),
                    index,
                    kind,
                    type_byte: v.type_byte,
                };
                self.out.vars.push(var.clone());
                self.scoped.push(var);
                return Ok(());
            }
            if v.kind != kind && self.lambda_depth == 0 {
                return Err(format!(
                    "variable {name} is already declared with another type"
                ));
            }
            // the GECK accepts a repeated declaration: it writes the variable again, same index
            self.out.vars.push(Var {
                name: name.to_string(),
                ..v
            });
            return Ok(());
        }
        // an existing variable keeps its index, and its type byte while that still fits the
        // declared kind (which byte a kind gets depends on the xNVSE version that compiled it)
        let (index, type_byte) = match self
            .prior
            .vars
            .iter()
            .find(|v| v.0.eq_ignore_ascii_case(name))
        {
            Some(v) => {
                let fits = v.2 == type_byte
                    || v.2 == kind.nvse_type()
                    || v.2 == u8::from(matches!(kind, VarKind::Int | VarKind::String));
                (v.1, if fits { v.2 } else { type_byte })
            }
            None => {
                let i = self.next_index;
                self.next_index += 1;
                (i, type_byte)
            }
        };
        self.out.vars.push(Var {
            name: name.to_string(),
            index,
            kind,
            type_byte,
        });
        Ok(())
    }

    /// 1-based index of a reference entry, adding it if new.
    fn reference(&mut self, entry: RefEntry) -> R<u16> {
        self.reference_at(entry, false)
    }

    /// A list can hold the same entry twice (edit history): the GECK takes the first match,
    /// except for a bare object in an expression (`Z`), where it takes the last.
    fn reference_at(&mut self, entry: RefEntry, last: bool) -> R<u16> {
        self.used.insert(entry);
        let found = if last {
            self.out.refs.iter().rposition(|e| *e == entry)
        } else {
            self.out.refs.iter().position(|e| *e == entry)
        };
        let i = match found {
            Some(i) => i,
            None => {
                self.out.refs.push(entry);
                self.out.refs.len() - 1
            }
        };
        len16(i + 1)
    }

    /// Reference index for a form named `name`. When the list holds the form more than once,
    /// the copy comes from `choice` (see `compile`), else from the default rule: the first copy,
    /// or the last when `last` (bare forms in expressions, and `PlayerREF`).
    fn form_ref(&mut self, name: &str, form_id: u32, last: bool) -> R<u16> {
        self.check_persistent(name, form_id)?;
        let entry = RefEntry::Form(form_id);
        let copies: Vec<usize> = (0..self.out.refs.len())
            .filter(|&i| self.out.refs[i] == entry)
            .collect();
        if copies.len() < 2 {
            return self.reference_at(entry, last);
        }
        // xNVSE's expression parser finds and adds references under labels of its own: the
        // GECK-compiled TFLetterThing has the player twice, `Begin OnTriggerEnter player`
        // using the first and `let s := player.GetName` the second
        let key = if self.in_nvse {
            format!("nvse:{}", name.to_ascii_lowercase())
        } else {
            name.to_ascii_lowercase()
        };
        if !self.spellings.iter().any(|s| s.0 == key) {
            self.spellings.push((key.clone(), copies.len()));
        }
        let pick = match self.choice.get(&key) {
            Some(&k) => copies[k.min(copies.len() - 1)],
            None if last => *copies.last().unwrap(),
            None => copies[0],
        };
        self.used.insert(entry);
        len16(pick + 1)
    }

    /// Reference index for the reference a command is called on (`name.Cmd`). A quest or a
    /// number variable is refused, as in the GECK. Other forms pass: the GECK takes a base
    /// object here (`Lucky38Faction.GetFactionRelation Player` in VMQHouseLockdownSCRIPT).
    fn caller(&mut self, name: &str) -> R<u16> {
        if let Some(v) = self.var(name) {
            if v.kind != VarKind::Ref {
                return Err(invalid_ref(name));
            }
        } else if let Some(f) = self.form(name) {
            if self.env.form_sig(f.form_id) == Some(*b"QUST") {
                return Err("Syntax error. Functions may not be called on quests.".into());
            }
        }
        self.ref_for(name)
    }

    /// The GECK refuses a placed reference that isn't persistent: the game may unload it.
    /// Only checked in script records, and for a reference named by its EditorID: a shipped
    /// dialogue result script names a reference that isn't persistent now (DeadMoney's
    /// NVDLC01EnemyTest, `VillaHarvester01Ref`), and a GECK-compiled mod script calls a
    /// command on one written as a quoted FormID (`"171B39".AddItemAlt` in AguaFria).
    fn check_persistent(&self, name: &str, form_id: u32) -> R<()> {
        if self.opts.result_script || self.env.form(name).is_none_or(|f| f.form_id != form_id) {
            return Ok(());
        }
        let placed = self
            .env
            .form_sig(form_id)
            .is_some_and(|s| paramtypes::PLACED.contains(&&s));
        match self.env.form_flags(form_id) {
            Some(flags) if placed && flags & env::FLAG_PERSISTENT == 0 => Err(format!(
                "Non-persistent reference '{name}' cannot be used in a script."
            )),
            _ => Ok(()),
        }
    }

    /// Reference index for a name used as an object: a ref variable or a form.
    fn ref_for(&mut self, name: &str) -> R<u16> {
        if let Some(v) = self.var(name) {
            let idx = v.index;
            return self.reference(RefEntry::Var(idx));
        }
        let f = self
            .form(name)
            .ok_or_else(|| format!("unknown object {name}"))?;
        // `player` and `PlayerREF` are both the player (0x14), but the GECK can hold them as two
        // list entries: the keyword takes the first match, the editor ID the last
        self.form_ref(name, f.form_id, name.eq_ignore_ascii_case("playerref"))
    }

    fn statement(&mut self, t: &[Tok]) -> R<()> {
        let quoted = self.quoted_form_ids(t);
        let t = quoted.as_deref().unwrap_or(t);
        let head = t[0].text().to_ascii_lowercase();
        self.check_place(&head, t)?;
        match head.as_str() {
            "scn" | "scriptname" => self.emit(0x1D, &[]),
            w if VarKind::from_keyword(w).is_some() => match t.get(2) {
                // `ref r = this`: a newer declaration with an assignment, one `let` statement
                // (no extra statement for a ref, and xNVSE's type byte)
                Some(op) if ["=", ":="].contains(&op.text()) => {
                    let mut rest = self.inline_declaration(t)?.to_vec();
                    rest[1] = Tok::Op(":=".into());
                    self.let_statement(&rest)
                }
                _ => self.declare(name_of(t)?, VarKind::from_keyword(w).unwrap()),
            },
            "let" => {
                let rest = self.inline_declaration(&t[1..])?;
                self.let_statement(rest)
            }
            "while" | "foreach" | "foreachalt" => self.loop_start(&head, &t[1..]),
            "loop" => self.loop_end(),
            "continue" | "break" => self.loop_jump(&head, &t[1..]),
            "begin" => self.begin(&t[1..]),
            "end" => {
                if let Some(f) = self.ifs.iter().rev().find(|f| !f.stray) {
                    return Err(mismatched(f.line));
                }
                if let Some(l) = self.loops.last() {
                    return Err(unclosed_loop(l));
                }
                if self.overrides.pop() == Some(true) {
                    // @PopExecutionContext
                    self.emit(0x154E, &[])?;
                }
                self.emit(0x11, &[])?;
                let (field, start, _) = self.blocks.pop().ok_or("End without Begin")?;
                let len = u32::try_from(self.out.code.len() - start).map_err(|e| e.to_string())?;
                self.out.code[field..field + 4].copy_from_slice(&len.to_le_bytes());
                Ok(())
            }
            "set" => self.set(&t[1..]),
            "if" | "elseif" => {
                let opened = if head == "elseif" {
                    self.close_branch()?
                } else {
                    Some(self.line)
                };
                let expr = self.expression(&t[1..])?;
                let mut p = vec![0, 0];
                push_u16(&mut p, len16(expr.len())?);
                p.extend(expr);
                let jump_at = self.out.code.len() + 4;
                self.emit(if head == "if" { 0x16 } else { 0x18 }, &p)?;
                self.ifs.push(IfFrame {
                    jump_at,
                    stmt: self.stmts - 1,
                    line: opened.unwrap_or(self.line),
                    stray: opened.is_none(),
                });
                Ok(())
            }
            "else" => {
                let opened = self.close_branch()?;
                let jump_at = self.out.code.len() + 4;
                self.emit(0x17, &[0, 0])?;
                self.ifs.push(IfFrame {
                    jump_at,
                    stmt: self.stmts - 1,
                    line: opened.unwrap_or(self.line),
                    stray: opened.is_none(),
                });
                Ok(())
            }
            "endif" => {
                self.close_branch()?;
                self.emit(0x19, &[])
            }
            "return" => self.emit(0x1E, &[]),
            _ => match self.bare_assignment(t) {
                // xNVSE: `x = expr` (or `x += expr`...) is `let x := expr`
                Some(t) => self.let_statement(&t),
                None => self.command_statement(t),
            },
        }
    }

    /// The GECK reads a quoted FormID (`"127EAC"`, `"84247"`) as the object it names: before a `.`
    /// (`"127EAC".Disable`, `"15F316".bDoOnce`) and as an operand in a vanilla `set` or `if`
    /// expression. Those strings become names; None when there are none. Only text that is a
    /// FormID of an existing record counts, and xNVSE expressions (`eval`, `let`) keep strings.
    fn quoted_form_ids(&self, t: &[Tok]) -> Option<Vec<Tok>> {
        let head = t.first()?.text().to_ascii_lowercase();
        let vanilla_expr = matches!(head.as_str(), "set" | "if" | "elseif")
            && !t
                .get(1)
                .is_some_and(|x| x.text().eq_ignore_ascii_case("eval"));
        let mut out: Option<Vec<Tok>> = None;
        for (i, tok) in t.iter().enumerate() {
            let Tok::Str(s) = tok else { continue };
            let before_dot = t.get(i + 1).is_some_and(|x| x.is_op("."));
            // before a `.`, a quoted EditorID is the form too (`"1EKeithREF".Disable`)
            if before_dot && !s.is_empty() && self.env.form(s).is_some() {
                out.get_or_insert_with(|| t.to_vec())[i] = Tok::Ident(s.clone());
                continue;
            }
            // an operand follows an operator, `(`, `to` or the `if`; after a command or another
            // argument it is a string argument (`GetFormFromMod "x.esm" "11BBFE"`)
            let operand = vanilla_expr
                && i > 0
                && match &t[i - 1] {
                    Tok::Op(o) => o != ")" && o != "]",
                    // `if "1000800" == r`, `set r to "1000800"`
                    Tok::Ident(w) => i == 1 || w.eq_ignore_ascii_case("to"),
                    _ => false,
                };
            // quoted, any length of hex will do (`"84247"`); as a name it is padded to 8
            let Some(id) = (before_dot || operand)
                .then(|| env::hex_form_id(&format!("{s:0>8}")))
                .flatten()
            else {
                continue;
            };
            let name = format!("{id:08X}");
            if s.is_empty() || s.len() > 8 || self.form(&name).is_none() {
                continue;
            }
            out.get_or_insert_with(|| t.to_vec())[i] = Tok::Ident(name);
        }
        out
    }

    /// A form by editor ID or, when no editor ID matches, by a FormID written as 6 to 8 hex
    /// digits (`0010AF14`), as the GECK reads it.
    fn form(&self, name: &str) -> Option<env::Form> {
        // several files can each define a form with this EditorID (three DLCs have their own
        // FadeToBlackAndBackQuickHalfsISFX); the one the record already references is the one
        // the script means
        let all = self.env.forms(name);
        if all.len() > 1 {
            if let Some(f) = all
                .iter()
                .find(|f| self.out.refs.contains(&RefEntry::Form(f.form_id)))
            {
                return Some(*f);
            }
        }
        self.env
            .form(name)
            .or_else(|| self.env.form_by_id(env::hex_form_id(name)?))
    }

    /// xNVSE: a type before a name declares it on the spot (`let array_var a := ...`,
    /// `foreach ref r <- ...`). The rest, without the type, is returned. A name already declared
    /// stays as it is.
    fn inline_declaration<'t>(&mut self, t: &'t [Tok]) -> R<&'t [Tok]> {
        let (Some(kind), Some(name)) = (
            t.first()
                .and_then(Tok::ident)
                .and_then(VarKind::from_keyword),
            t.get(1).and_then(Tok::ident),
        ) else {
            return Ok(t);
        };
        if self.var(name).is_none() {
            // unlike a `ref` line, this declaration is part of a statement, not one of its own
            let stmts = self.stmts;
            self.declare_as(name, kind, kind.nvse_type())?;
            self.stmts = stmts;
        }
        Ok(&t[1..])
    }

    /// A statement that is an assignment without `let`: the tokens to compile as a `let`
    /// (`=` becomes `:=`), or None for an ordinary command line.
    fn bare_assignment(&self, t: &[Tok]) -> Option<Vec<Tok>> {
        let head = t.first()?.ident()?;
        if self.env.command(head).is_some() && self.var(head).is_none() {
            return None;
        }
        let mut depth = 0i32;
        for (i, tok) in t.iter().enumerate() {
            let Tok::Op(op) = tok else { continue };
            match op.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "=" | ":=" | "+=" | "-=" | "*=" | "/=" if depth == 0 && i > 0 => {
                    let mut out = t.to_vec();
                    if tok.is_op("=") {
                        out[i] = Tok::Op(":=".into());
                    }
                    return Some(out);
                }
                _ => {}
            }
        }
        None
    }

    /// Patch the jump count of the innermost open if/elseif/else branch. Returns the line of
    /// the `if` that opened it, None when nothing was open.
    fn close_branch(&mut self) -> R<Option<usize>> {
        // the GECK compiles unbalanced branches: with nothing open there is nothing to patch
        let Some(f) = self.ifs.pop() else {
            return Ok(None);
        };
        let jump = len16(self.stmts - f.stmt - 1)?;
        self.out.code[f.jump_at..f.jump_at + 2].copy_from_slice(&jump.to_le_bytes());
        Ok((!f.stray).then_some(f.line))
    }

    /// Is a statement starting with `head` allowed where it is? A script record starts with
    /// `scn`, has only one, and keeps its commands inside Begin blocks. (An `else` or
    /// `elseif` after an `else` compiles: shipped scripts have both.)
    fn check_place(&mut self, head: &str, t: &[Tok]) -> R<()> {
        let first = !self.started;
        self.started = true;
        if self.opts.result_script || self.lambda_depth > 0 {
            return Ok(());
        }
        if matches!(head, "scn" | "scriptname") {
            if self.named {
                return Err("a script has only one \"scriptname\" line".into());
            }
            self.named = true;
            return Ok(());
        }
        if first || !self.named {
            return Err(NEEDS_SCN.into());
        }
        // a declaration may stand outside a block; one with a value (`ref r = this`) is a `let`
        let declaration = VarKind::from_keyword(head).is_some()
            && !t.get(2).is_some_and(|op| ["=", ":="].contains(&op.text()));
        if self.blocks.is_empty() && !declaration && !matches!(head, "begin" | "end") {
            return Err("All script commands must be inside a begin/end block.".into());
        }
        Ok(())
    }

    /// At the end of the source: everything opened is closed.
    fn finish(&self) -> Result<(), (usize, String)> {
        if !self.opts.result_script && !self.named {
            return Err((1, NEEDS_SCN.into()));
        }
        if let Some(&(_, _, line)) = self.blocks.last() {
            return Err((
                line,
                format!("Begin without matching end starting on line {line}."),
            ));
        }
        if let Some(f) = self.ifs.iter().rev().find(|f| !f.stray) {
            return Err((f.line, mismatched(f.line)));
        }
        if let Some(l) = self.loops.last() {
            return Err((l.line, unclosed_loop(l)));
        }
        Ok(())
    }

    fn begin(&mut self, t: &[Tok]) -> R<()> {
        let name = t
            .first()
            .and_then(Tok::ident)
            .ok_or("Begin needs a block type")?;
        // `Begin _Function`: the block compiles with xNVSE's compiler override
        let (name, overrides) = match name.strip_prefix('_') {
            Some(rest) if !rest.is_empty() => (rest, true),
            _ => (name, false),
        };
        if !self.blocks.is_empty() {
            return Err("Nested begin/end blocks are not allowed.".into());
        }
        let block = self
            .env
            .block(name)
            .ok_or_else(|| format!("unknown block type {name}"))?
            .clone();
        let mut p = Vec::new();
        push_u16(
            &mut p,
            u16::try_from(block.opcode).map_err(|e| e.to_string())?,
        );
        p.extend_from_slice(&[0; 4]); // block length, patched at End
        if block.name.eq_ignore_ascii_case("Function") {
            p.extend(self.function_params(&t[1..])?);
        } else {
            // the GECK drops arguments to a block that takes none
            // (`BEGIN ScriptEffectStart EnchARCHIMEDESEffect` in VHeliosARCHIMEDESEffectScript)
            if block.params.is_empty() && t.len() > 1 {
                self.warn(format!(
                    "Begin {} takes no arguments: {} is ignored",
                    block.name,
                    t[1].text()
                ));
            }
            if overrides && !block.params.is_empty() {
                // a `_` block's own arguments are xNVSE expressions, marked FEFF
                let mut pos = 1;
                p.extend_from_slice(&[0xFE, 0xFF]);
                p.extend(self.expression_args(&block, t, &mut pos)?);
            } else {
                p.extend(self.arguments(&block, &t[1..])?);
            }
        }
        // statement header (4 bytes) + event code (2) = where the length field starts
        let field = self.out.code.len() + 4 + 2;
        self.emit(0x10, &p)?;
        self.blocks.push((field, self.out.code.len(), self.line));
        self.overrides.push(overrides);
        if overrides {
            // @PushExecutionContext
            self.emit(0x154D, &[])?;
        }
        Ok(())
    }

    fn set(&mut self, t: &[Tok]) -> R<()> {
        let to = t
            .iter()
            .position(|x| matches!(x, Tok::Ident(s) if s.eq_ignore_ascii_case("to")))
            .ok_or("set without to")?;
        let mut p = self.target(&t[..to])?;
        let expr = self.expression(&t[to + 1..])?;
        push_u16(&mut p, len16(expr.len())?);
        p.extend(expr);
        self.emit(0x15, &p)
    }

    /// The variable a `set` writes: `var`, or `Quest.var` / `ref.var`.
    fn target(&mut self, t: &[Tok]) -> R<Vec<u8>> {
        match t {
            [Tok::Ident(v)] => {
                if let Some(var) = self.var(v) {
                    let mut p = vec![var.code()];
                    push_u16(&mut p, len16(var.index as usize)?);
                    return Ok(p);
                }
                match self.form(v) {
                    Some(f) if f.kind == FormKind::Global => {
                        let mut p = vec![b'G'];
                        let r = self.reference(RefEntry::Form(f.form_id))?;
                        push_u16(&mut p, r);
                        Ok(p)
                    }
                    _ => Err(format!("unknown variable {v}")),
                }
            }
            [Tok::Ident(obj), dot, Tok::Ident(v)] if dot.is_op(".") => self.remote_var(obj, v),
            _ => Err("cannot set this".into()),
        }
    }

    /// The reference index of `obj` and its script's variable `var`.
    fn remote(&mut self, obj: &str, var: &str) -> R<(u16, Var)> {
        let form = self
            .form(obj)
            .ok_or_else(|| format!("unknown object {obj}"))?;
        self.check_persistent(obj, form.form_id)?;
        let vars = self
            .env
            .script_vars(form.form_id)
            .ok_or_else(|| format!("{obj} has no script"))?;
        let v = vars
            .into_iter()
            .find(|v| v.name.eq_ignore_ascii_case(var))
            .ok_or_else(|| format!("{obj} has no variable {var}"))?;
        let r = self.reference(RefEntry::Form(form.form_id))?;
        Ok((r, v))
    }

    /// `r` + reference index + variable code + index, for `obj.var`.
    fn remote_var(&mut self, obj: &str, var: &str) -> R<Vec<u8>> {
        let form = self
            .form(obj)
            .ok_or_else(|| format!("unknown object {obj}"))?;
        self.check_persistent(obj, form.form_id)?;
        let vars = self
            .env
            .script_vars(form.form_id)
            .ok_or_else(|| format!("{obj} has no script"))?;
        let v = vars
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(var))
            .ok_or_else(|| format!("{obj} has no variable {var}"))?;
        let r = self.reference(RefEntry::Form(form.form_id))?;
        let mut p = vec![b'r'];
        push_u16(&mut p, r);
        p.push(v.code());
        push_u16(&mut p, len16(v.index as usize)?);
        Ok(p)
    }

    fn command_statement(&mut self, t: &[Tok]) -> R<()> {
        let (prefix, rest) = self.ref_prefix(t)?;
        let name = rest
            .first()
            .and_then(Tok::ident)
            .ok_or("expected a command")?;
        if let (Some(r), true) = (prefix, name.eq_ignore_ascii_case("set")) {
            // `REF.Set x to 0`: the GECK writes the reference prefix, then the set
            push_u16(&mut self.out.code, 0x1C);
            push_u16(&mut self.out.code, r);
            return self.set(&rest[1..]);
        }
        let cmd = self
            .env
            .command(name)
            .ok_or_else(|| format!("unknown command {name}"))?
            .clone();
        let args = if matches!(&cmd.parse, ParseKind::Expression)
            || matches!(&cmd.parse, ParseKind::Special(s) if s.eq_ignore_ascii_case("call"))
        {
            let mut pos = 1;
            let a = self.command_args_at(&cmd, rest, &mut pos, false)?;
            if pos != rest.len() {
                return Err(format!(
                    "unexpected {} in {} arguments",
                    rest[pos].text(),
                    cmd.name
                ));
            }
            a
        } else if self.overridden(&cmd) {
            let mut pos = 1;
            let a = self.override_args(&cmd, rest, &mut pos)?;
            if pos != rest.len() {
                return Err(format!(
                    "unexpected {} in {} arguments",
                    rest[pos].text(),
                    cmd.name
                ));
            }
            a
        } else {
            self.arguments(&cmd, &rest[1..])?
        };
        if let Some(r) = prefix {
            push_u16(&mut self.out.code, 0x1C);
            push_u16(&mut self.out.code, r);
        }
        self.emit(u16::try_from(cmd.opcode).map_err(|e| e.to_string())?, &args)
    }

    /// `obj.` in front of a command: the reference index of `obj`.
    fn ref_prefix<'t>(&mut self, t: &'t [Tok]) -> R<(Option<u16>, &'t [Tok])> {
        if let [Tok::Ident(obj), dot, rest @ ..] = t {
            if dot.is_op(".") {
                return Ok((Some(self.caller(obj)?), rest));
            }
        }
        // a `.` with nothing before it (`.evp`): the GECK writes the command alone
        if let [dot, rest @ ..] = t {
            if dot.is_op(".") && rest.first().and_then(Tok::ident).is_some() {
                self.warn(format!(
                    "`.{}` has no reference before the `.`",
                    rest[0].text()
                ));
                return Ok((None, rest));
            }
        }
        Ok((None, t))
    }

    /// Encode a command's (or block's) arguments: count + each argument, or nothing when the
    /// command takes no parameters at all.
    fn arguments(&mut self, cmd: &Command, t: &[Tok]) -> R<Vec<u8>> {
        if t.is_empty() && cmd.parse == ParseKind::Nvse {
            // a plugin command can gain or lose optional parameters between versions: with
            // none given, the record shows whether it wrote a count (0) or nothing
            let op = u16::try_from(cmd.opcode).unwrap_or(0).to_le_bytes();
            let seen = |tail: &[u8]| {
                let mut pat = op.to_vec();
                pat.extend_from_slice(tail);
                self.prior.code.windows(pat.len()).any(|w| w == pat)
            };
            let (count, none) = (seen(&[2, 0, 0, 0]), seen(&[0, 0]));
            if count != none {
                return Ok(if count { vec![0, 0] } else { Vec::new() });
            }
        }
        if cmd.params.is_empty() && matches!(cmd.parse, ParseKind::Vanilla | ParseKind::Nvse) {
            // the GECK ignores whatever follows a command that takes no parameters, even an
            // expression (`getfurnituremarkerid == 26`)
            return Ok(Vec::new());
        }
        let (mut args, star) = split_args(t)?;
        if star {
            self.warn(format!(
                "`*` ends the arguments of {}: the rest of the line is ignored",
                cmd.name
            ));
        }
        if cmd.parse == ParseKind::Nvse {
            // xNVSE format strings: %r becomes a newline and %q a quote when compiled
            for a in &mut args {
                for tok in a.iter_mut() {
                    if let Tok::Str(s) = tok {
                        *s = s.replace("%r", "\n").replace("%q", "\"");
                    }
                }
            }
        }
        match &cmd.parse {
            ParseKind::Vanilla | ParseKind::Nvse => {}
            ParseKind::Special(s) if s == "ShowMessage" || s == "ShowWarning" => {
                return self.message_arguments(cmd, &args);
            }
            _ => {
                return Err(format!(
                    "{} uses a compiler geckcmp does not support yet",
                    cmd.name
                ))
            }
        }
        if args.len() > cmd.params.len() {
            // the GECK's own parser stops after the last parameter and ignores the rest
            // (`Begin OnTriggerEnter RefA RefB`)
            if cmd.parse != ParseKind::Vanilla {
                return Err(format!("too many arguments for {}", cmd.name));
            }
            self.warn(format!(
                "{} takes {} argument(s); the rest are ignored",
                cmd.name,
                cmd.params.len()
            ));
            args.truncate(cmd.params.len());
        }
        let mut p = Vec::new();
        push_u16(&mut p, len16(args.len())?);
        for (i, (arg, param)) in args.iter().zip(&cmd.params).enumerate() {
            // the GECK's own parser checks a form against the parameter type, and so does
            // xNVSE's default parser (Cmd_Default_Parse hands the line to it); xNVSE's
            // expression parser checks only that it is a form
            let slot =
                matches!(cmd.parse, ParseKind::Vanilla | ParseKind::Nvse).then_some(ArgSlot {
                    cmd: &cmd.name,
                    index: i + 1,
                    label: &param.label,
                });
            p.extend(self.argument(param.type_id, arg, slot)?);
        }
        // after the arguments given, so a misspelled name is reported as that
        missing_argument(cmd, args.len())?;
        Ok(p)
    }

    /// ShowMessage / ShowWarning: the message (a form, or a string for ShowWarning), then the
    /// format variables (count + each), then an optional number (u32, 0 when absent).
    fn message_arguments(&mut self, cmd: &Command, args: &[Vec<Tok>]) -> R<Vec<u8>> {
        let (first, rest) = args
            .split_first()
            .ok_or_else(|| format!("{} needs a message", cmd.name))?;
        let mut p = Vec::new();
        push_u16(&mut p, 1);
        let slot = cmd.params.first().map(|p| ArgSlot {
            cmd: &cmd.name,
            index: 1,
            label: &p.label,
        });
        p.extend(self.argument(cmd.params.first().map_or(0x00, |p| p.type_id), first, slot)?);
        let (vars, number) = match rest.last() {
            Some(last) if matches!(last.as_slice(), [Tok::Num(_)] | [Tok::Op(_), Tok::Num(_)]) => {
                let text: String = last.iter().map(Tok::text).collect();
                if text.contains('.') {
                    return Err("Message time must be an integer.".into());
                }
                let n = text.parse::<f64>().map_err(|e| e.to_string())? as u32;
                (&rest[..rest.len() - 1], n)
            }
            _ => (rest, 0),
        };
        push_u16(&mut p, len16(vars.len())?);
        for v in vars {
            match v.as_slice() {
                [Tok::Ident(obj), dot, Tok::Ident(var)] if dot.is_op(".") => {
                    p.extend(self.remote_var(obj, var)?);
                }
                [Tok::Ident(name)] => {
                    if let Some(var) = self.var(name) {
                        p.push(var.code());
                        push_u16(&mut p, len16(var.index as usize)?);
                    } else {
                        match self.form(name) {
                            Some(f) if f.kind == FormKind::Global => {
                                p.push(b'G');
                                let r = self.reference(RefEntry::Form(f.form_id))?;
                                push_u16(&mut p, r);
                            }
                            _ => return Err(format!("unknown variable {name}")),
                        }
                    }
                }
                _ => return Err(format!("bad format variable in {}", cmd.name)),
            }
        }
        if cmd.name.eq_ignore_ascii_case("ShowMessage") {
            p.extend_from_slice(&number.to_le_bytes());
        }
        Ok(p)
    }

    fn argument(&mut self, type_id: u32, arg: &[Tok], slot: Option<ArgSlot>) -> R<Vec<u8>> {
        if arg.first().is_some_and(|x| x.is_op("(")) {
            // xNVSE: a parenthesized argument is an inline expression, marked 0xFFFF
            let mut pos = 0;
            let expr = self.nv_expr(arg, &mut pos, 0)?;
            let mut p = vec![0xFF, 0xFF];
            push_u16(&mut p, len16(expr.len() + 2)?);
            p.extend(expr);
            return Ok(p);
        }
        if let [Tok::Ident(obj), dot, Tok::Ident(var)] = arg {
            if dot.is_op(".") && type_id != 0x00 {
                return self.remote_var(obj, var);
            }
        }
        let mut p = Vec::new();
        let text: String = arg.iter().map(Tok::text).collect();
        match type_id {
            0x00 => {
                push_u16(&mut p, len16(text.len())?);
                p.extend(text.bytes());
            }
            0x08 => {
                // the GECK reads only the first letter: `GetAngle zang` is `GetAngle Z`
                let axis = text.bytes().next().map(|b| b.to_ascii_lowercase());
                if !matches!(axis, Some(b'x'..=b'z')) {
                    let label = slot
                        .map(|s| s.label.trim())
                        .filter(|l| !l.is_empty())
                        .unwrap_or("Axis");
                    return Err(format!("Axis (X,Y,Z) required for parameter {label}."));
                }
                if text.len() > 1 {
                    self.warn(format!(
                        "{text} read as axis {}",
                        text[..1].to_ascii_uppercase()
                    ));
                }
                p.push(text.as_bytes()[0].to_ascii_uppercase());
            }
            0x05 | 0x0A | 0x12 | 0x29 | 0x37 => {
                let v = self.env.enum_value(type_id, &text).ok_or_else(|| {
                    format!("unknown value {text} for parameter type {type_id:#x}")
                })?;
                push_u16(&mut p, v);
            }
            // an output variable (xNVSE's WorldToScreen): the variable itself
            0x2D if self.var(&text).is_some() => {
                let v = self.var(&text).unwrap();
                p.push(v.code());
                push_u16(&mut p, len16(v.index as usize)?);
            }
            // integer, short, float, and xNVSE double (0x2C, written like a float)
            0x01 | 0x17 | 0x02 | 0x2C => {
                if let Some(v) = self.var(&text) {
                    p.push(v.code());
                    push_u16(&mut p, len16(v.index as usize)?);
                } else if let Ok(x) = text.parse::<f64>() {
                    if matches!(type_id, 0x02 | 0x2C) {
                        p.push(b'z');
                        p.extend_from_slice(&x.to_le_bytes());
                    } else {
                        p.push(b'n');
                        p.extend_from_slice(&(x as i32).to_le_bytes());
                    }
                } else if let Some(f) = self.form(&text) {
                    // a global variable as a number
                    if f.kind != FormKind::Global && self.env.form_sig(f.form_id).is_some() {
                        return Err(format!(
                            "{text} is not a number or a global variable{}",
                            slot.map(|s| format!(" (parameter {} of {})", s.index, s.cmd))
                                .unwrap_or_default()
                        ));
                    }
                    let r = self.reference(RefEntry::Form(f.form_id))?;
                    p.push(if f.kind == FormKind::Global {
                        b'G'
                    } else {
                        b'r'
                    });
                    push_u16(&mut p, r);
                } else {
                    return Err(format!("bad number {text}"));
                }
            }
            // xNVSE's any-form parameter takes a number as a FormID in hex (`... player 1`)
            0x3D if self.var(&text).is_none()
                && self.form(&text).is_none()
                && !text.is_empty()
                && text.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                p.push(b'r');
                let id = u32::from_str_radix(&text, 16).map_err(|e| e.to_string())?;
                let r = self.reference(RefEntry::Form(id))?;
                push_u16(&mut p, r);
            }
            _ => {
                p.push(b'r');
                let r = self.object_arg(&text, type_id, slot)?;
                push_u16(&mut p, r);
            }
        }
        Ok(p)
    }

    /// Reference index for an object parameter's argument. Besides a ref variable or a form's
    /// EditorID, the GECK takes a FormID written in hex, any length (`player.AddItem 4240 1`,
    /// `AddPerk 3131`), when a record has it. For an actor-base parameter (`SetEssential
    /// CraigBooneREF 1`) a placed reference stands for its base object, and only the base is
    /// referenced. With `slot`, a form of a type the parameter doesn't take is an error, as in
    /// the GECK; a ref variable's form is only known in game and is never checked.
    fn object_arg(&mut self, text: &str, type_id: u32, slot: Option<ArgSlot>) -> R<u16> {
        if let Some(v) = self.var(text) {
            if v.kind != VarKind::Ref {
                return Err(invalid_ref(text));
            }
            return self.ref_for(text);
        }
        let form = match self.form(text) {
            Some(f) => Some(f),
            None => {
                let hex = !text.is_empty()
                    && text.len() <= 8
                    && text.bytes().all(|b| b.is_ascii_hexdigit());
                let f = hex
                    .then(|| u32::from_str_radix(text, 16).ok())
                    .flatten()
                    .and_then(|id| match id {
                        // the player is hardcoded in the game, not a record (`moveto 14`)
                        env::PLAYER_REF => Some(env::Form {
                            form_id: id,
                            kind: FormKind::Other,
                        }),
                        _ => self.env.form_by_id(id),
                    });
                if let Some(f) = f {
                    self.warn(format!(
                        "{text} is read as the FormID {:08X}, not a name",
                        f.form_id
                    ));
                }
                f
            }
        };
        let Some(f) = form else {
            return Err(format!("unknown object {text}"));
        };
        let id = match type_id {
            PARAM_ACTOR_BASE => self.env.base_form(f.form_id).unwrap_or(f.form_id),
            _ => f.form_id,
        };
        if let Some(slot) = slot {
            self.check_form_type(text, f.form_id, id, type_id, slot)?;
        }
        self.form_ref(text, id, text.eq_ignore_ascii_case("playerref"))
    }

    /// Refuse a form whose record type the parameter doesn't accept. `id` is the form written
    /// (for an actor-base parameter, a placed reference's base); an unknown record type or
    /// parameter type passes.
    fn check_form_type(
        &self,
        text: &str,
        given: u32,
        id: u32,
        type_id: u32,
        slot: ArgSlot,
    ) -> R<()> {
        let Some((type_name, rule)) = paramtypes::accepts(type_id) else {
            return Ok(());
        };
        // the player is a hardcoded reference whose base is the player NPC_
        let id = if type_id == PARAM_ACTOR_BASE && id == env::PLAYER_REF {
            PLAYER_BASE
        } else {
            id
        };
        let Some(sig) = self.env.form_sig(id) else {
            return Ok(());
        };
        if rule.allows(&sig) {
            return Ok(());
        }
        // a FormID in hex says little: name the record and the file that holds it
        let hex = !text.is_empty()
            && text.bytes().all(|b| b.is_ascii_hexdigit())
            && self.env.form(text).is_none();
        let origin = hex.then(|| self.env.form_origin(id)).flatten();
        let kind = paramtypes::describe(&sig);
        let article = paramtypes::article(&kind);
        let detail = match origin {
            Some(o) => match o.editor_id {
                Some(e) => format!(" {e} from {}", o.file),
                None => format!(" from {}", o.file),
            },
            None => String::new(),
        };
        let what = if id == given {
            format!("{text} is {article} {kind}{detail}")
        } else {
            format!("{text}'s base is {article} {kind}{detail}")
        };
        let label = if slot.label.trim().is_empty() {
            type_name
        } else {
            slot.label.trim()
        };
        Err(format!(
            "wrong object type: {what}, not valid for parameter {} ({label}) of {}",
            slot.index, slot.cmd
        ))
    }

    /// Compile an expression to postfix tokens, each preceded by a space.
    fn expression(&mut self, t: &[Tok]) -> R<Vec<u8>> {
        let mut out = Vec::new();
        let mut pos = 0;
        self.expr_bp(t, &mut pos, 0, &mut out)?;
        if pos != t.len() {
            return Err(format!("unexpected {} in expression", t[pos].text()));
        }
        Ok(out)
    }

    /// Note something the GECK accepts that is likely a mistake, at the current line.
    pub(crate) fn warn(&mut self, message: String) {
        let w = (self.line, escape(&message));
        if !self.out.warnings.contains(&w) {
            self.out.warnings.push(w);
        }
    }

    /// Note something worth knowing about the source, at the current line.
    pub(crate) fn info(&mut self, message: String) {
        let i = (self.line, escape(&message));
        if !self.out.info.contains(&i) {
            self.out.info.push(i);
        }
    }

    /// One level deeper into an expression; an error past MAX_DEPTH.
    fn nest<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        if self.depth >= MAX_DEPTH {
            return Err("expression nested too deeply".into());
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }

    fn expr_bp(&mut self, t: &[Tok], pos: &mut usize, min: u8, out: &mut Vec<u8>) -> R<()> {
        self.nest(|c| c.expr_bp_at(t, pos, min, out))
    }

    fn operand(&mut self, t: &[Tok], pos: &mut usize, out: &mut Vec<u8>) -> R<()> {
        self.nest(|c| c.operand_at(t, pos, out))
    }

    /// Precedence climbing; binary operators are written after both operands.
    fn expr_bp_at(&mut self, t: &[Tok], pos: &mut usize, min: u8, out: &mut Vec<u8>) -> R<()> {
        // a binary operator where an operand belongs (`a && && b`): the GECK converts to postfix
        // with an operator stack and never checks for operands, so the slot stays empty and the
        // operator joins the chain. `-` is unary minus there.
        match t.get(*pos) {
            Some(Tok::Op(op)) if op != "-" && binary_prec(op).is_some() => {
                self.warn(format!("missing operand before {op}"));
            }
            _ => self.operand(t, pos, out)?,
        }
        // an operand right after another, with no operator between (`GetWeaponItemMod 2 W 2`,
        // one argument too many; `Timer GetSecondsPassed`, a missing `+`): the GECK writes it
        // as one more operand
        while let Some(tok @ (Tok::Num(_) | Tok::Ident(_))) = t.get(*pos) {
            self.warn(format!("no operator before {}", tok.text()));
            self.operand(t, pos, out)?;
        }
        while let Some(Tok::Op(op)) = t.get(*pos) {
            let Some(prec) = binary_prec(op) else { break };
            if prec < min {
                break;
            }
            let op = op.clone();
            *pos += 1;
            self.expr_bp(t, pos, prec + 1, out)?;
            out.push(b' ');
            out.extend(op.bytes());
        }
        Ok(())
    }

    fn operand_at(&mut self, t: &[Tok], pos: &mut usize, out: &mut Vec<u8>) -> R<()> {
        let tok = t.get(*pos).ok_or("expression ends early")?.clone();
        *pos += 1;
        match &tok {
            Tok::Op(o) if o == "(" => {
                self.expr_bp(t, pos, 0, out)?;
                if !t.get(*pos).is_some_and(|x| x.is_op(")")) {
                    return Err("missing )".into());
                }
                *pos += 1;
                Ok(())
            }
            Tok::Op(o) if o == "-" => {
                // unary minus, even on a literal: the operand, then a postfix ~
                if t.get(*pos).is_some_and(|x| x.is_op("-")) {
                    // `--60`: the GECK's operator stack pops this ~ when the next arrives, so
                    // it comes first (`~ 60 ~`)
                    self.warn("two minus signs in a row".into());
                    out.extend_from_slice(b" ~");
                    return self.operand(t, pos, out);
                }
                self.operand(t, pos, out)?;
                out.extend_from_slice(b" ~");
                Ok(())
            }
            Tok::Num(n) => {
                out.push(b' ');
                out.extend(n.bytes());
                // `x == 1, y == 1`: the GECK splits an expression at spaces and operators, so
                // a comma after a number stays in its token
                if t.get(*pos).is_some_and(|x| x.is_op(",")) {
                    self.warn(format!("{n}, read as one token"));
                    out.push(b',');
                    *pos += 1;
                }
                Ok(())
            }
            Tok::Ident(name) => {
                out.push(b' ');
                // obj.member
                if t.get(*pos).is_some_and(|x| x.is_op(".")) {
                    let member = t
                        .get(*pos + 1)
                        .and_then(Tok::ident)
                        .ok_or("expected a name after .")?
                        .to_string();
                    *pos += 2;
                    if let Some(cmd) = self.env.command(&member).cloned() {
                        let r = self.caller(name)?;
                        out.push(b'r');
                        push_u16(out, r);
                        return self.call(&cmd, t, pos, out);
                    }
                    let v = self.remote_var(name, &member)?;
                    out.extend(v);
                    return Ok(());
                }
                if let Some(v) = self.var(name) {
                    out.push(v.code());
                    push_u16(out, len16(v.index as usize)?);
                    return Ok(());
                }
                if let Some(cmd) = self.env.command(name).cloned() {
                    return self.call(&cmd, t, pos, out);
                }
                if let Some(f) = self.form(name) {
                    let r = self.form_ref(name, f.form_id, f.kind != FormKind::Global)?;
                    out.push(if f.kind == FormKind::Global {
                        b'G'
                    } else {
                        b'Z'
                    });
                    push_u16(out, r);
                    return Ok(());
                }
                Err(format!("unknown name {name}"))
            }
            other => Err(format!("unexpected {} in expression", other.text())),
        }
    }

    /// A function call inside an expression: `X` + opcode + argument length + arguments.
    /// Arguments are taken greedily, one token each, up to the command's parameter count.
    fn call(&mut self, cmd: &Command, t: &[Tok], pos: &mut usize, out: &mut Vec<u8>) -> R<()> {
        if matches!(&cmd.parse, ParseKind::Expression)
            || matches!(&cmd.parse, ParseKind::Special(s) if s.eq_ignore_ascii_case("call"))
        {
            // e.g. `if eval (a == b)`: xNVSE arguments inside a vanilla expression
            let a = self.command_args_at(cmd, t, pos, false)?;
            out.push(b'X');
            push_u16(out, u16::try_from(cmd.opcode).map_err(|e| e.to_string())?);
            push_u16(out, len16(a.len())?);
            out.extend(a);
            return Ok(());
        }
        if self.overridden(cmd) {
            let a = self.override_args(cmd, t, pos)?;
            out.push(b'X');
            push_u16(out, u16::try_from(cmd.opcode).map_err(|e| e.to_string())?);
            push_u16(out, len16(a.len())?);
            out.extend(a);
            return Ok(());
        }
        let mut args: Vec<&[Tok]> = Vec::new();
        while args.len() < cmd.params.len() {
            match t.get(*pos) {
                // `IsKeyPressed EMLean.iLeanLeftKey`: a quest or reference variable
                Some(Tok::Ident(_))
                    if t.get(*pos + 1).is_some_and(|x| x.is_op("."))
                        && matches!(t.get(*pos + 2), Some(Tok::Ident(_))) =>
                {
                    args.push(&t[*pos..*pos + 3]);
                    *pos += 3;
                }
                Some(Tok::Ident(_)) | Some(Tok::Num(_)) | Some(Tok::Str(_)) => {
                    args.push(&t[*pos..*pos + 1]);
                    *pos += 1;
                }
                // a parenthesized argument is an xNVSE expression for any command
                Some(Tok::Op(o)) if o == "(" => {
                    let end = nvse::matching_paren(t, *pos)?;
                    args.push(&t[*pos..=end]);
                    *pos = end + 1;
                }
                // `ListGetFormIndex List, rForm > -1`, `GetFirstRef 43, -1`: a comma between
                // arguments
                Some(Tok::Op(o))
                    if o == ","
                        && !args.is_empty()
                        && match t.get(*pos + 1) {
                            Some(Tok::Ident(_) | Tok::Num(_) | Tok::Str(_)) => true,
                            Some(x) => x.is_op("-") && matches!(t.get(*pos + 2), Some(Tok::Num(_))),
                            None => false,
                        } =>
                {
                    *pos += 1;
                }
                // `$sText`: a string variable's text
                Some(Tok::Op(o)) if o == "$" && matches!(t.get(*pos + 1), Some(Tok::Ident(_))) => {
                    args.push(&t[*pos..*pos + 2]);
                    *pos += 2;
                }
                // a negative number
                Some(Tok::Op(o)) if o == "-" && matches!(t.get(*pos + 1), Some(Tok::Num(_))) => {
                    args.push(&t[*pos..*pos + 2]);
                    *pos += 2;
                }
                _ => break,
            }
        }
        let flat: Vec<Tok> = args
            .iter()
            .enumerate()
            .flat_map(|(i, a)| {
                let mut v = a.to_vec();
                if i + 1 < args.len() {
                    v.push(Tok::Op(",".into()));
                }
                v
            })
            .collect();
        let a = self.arguments(cmd, &flat)?;
        out.push(b'X');
        push_u16(out, u16::try_from(cmd.opcode).map_err(|e| e.to_string())?);
        push_u16(out, len16(a.len())?);
        out.extend(a);
        Ok(())
    }
}

const NEEDS_SCN: &str = "You need to start scripts with \"scriptname ScriptName\".";

/// The GECK's "Missing parameter": fewer arguments than the command has required parameters.
/// Counted, not matched by position: a format string's optional variables come before a
/// required parameter (`sv_Count "%z" sText`: the format, its variables, then the string
/// variable), and how many variables there are depends on the format.
pub(crate) fn missing_argument(cmd: &Command, given: usize) -> R<()> {
    let Some((i, p)) = cmd
        .params
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.optional)
        .nth(given)
    else {
        return Ok(());
    };
    let label = match p.label.trim() {
        "" => paramtypes::accepts(p.type_id).map_or_else(|| format!("{}", i + 1), |a| a.0.into()),
        l => l.to_string(),
    };
    Err(format!("missing parameter {label} of {}", cmd.name))
}

fn invalid_ref(name: &str) -> String {
    format!(
        "Invalid reference '{name}' (only object references and reference variables are \
         allowed in this context)."
    )
}

pub(crate) fn mismatched(line: usize) -> String {
    format!("Mismatched if/else/endif block starting on line {line}.")
}

fn unclosed_loop(l: &LoopFrame) -> String {
    format!(
        "{} without matching loop starting on line {}.",
        l.name, l.line
    )
}

fn name_of(t: &[Tok]) -> R<&str> {
    t.get(1)
        .and_then(Tok::ident)
        .ok_or_else(|| "expected a variable name".into())
}

/// Split argument tokens on commas and spaces; `-` before a number joins it. The flag says
/// whether a `*` ended them early.
fn split_args(t: &[Tok]) -> R<(Vec<Vec<Tok>>, bool)> {
    let mut args = Vec::new();
    let mut i = 0;
    while i < t.len() {
        match &t[i] {
            // the GECK's argument parser treats a colon as a separator, like a comma
            // (`ShowMessage SomeMSG:` with a typo for `;`)
            Tok::Op(o) if o == "," || o == ":" => i += 1,
            // `SetName $sText rForm`: a string variable's text, written as `$sText`
            Tok::Op(o) if o == "$" && matches!(t.get(i + 1), Some(Tok::Ident(_))) => {
                args.push(vec![t[i].clone(), t[i + 1].clone()]);
                i += 2;
            }
            Tok::Op(o) if o == "(" => {
                let end = nvse::matching_paren(t, i)?;
                args.push(t[i..=end].to_vec());
                i = end + 1;
            }
            Tok::Op(o) if o == "-" && matches!(t.get(i + 1), Some(Tok::Num(_))) => {
                args.push(vec![t[i].clone(), t[i + 1].clone()]);
                i += 2;
            }
            Tok::Op(o)
                if o == "." && !args.is_empty() && matches!(t.get(i + 1), Some(Tok::Ident(_))) =>
            {
                let last: &mut Vec<Tok> = args.last_mut().unwrap();
                last.push(t[i].clone());
                last.push(t[i + 1].clone());
                i += 2;
            }
            // a `*` where an argument would start ends the arguments, and the GECK drops the
            // rest (`ApplyImageSpaceModifier SomeISFX *`, `AddItem Caps001 200 * Q.iCount`)
            Tok::Op(o) if o == "*" => return Ok((args, true)),
            Tok::Op(o) => return Err(format!("unexpected {o} in arguments")),
            tok => {
                args.push(vec![tok.clone()]);
                i += 1;
            }
        }
    }
    Ok((args, false))
}

/// A binary operator's precedence in GECK expressions; in the GECK, || binds tighter than &&.
fn binary_prec(op: &str) -> Option<u8> {
    Some(match op {
        "&&" => 1,
        "||" => 2,
        "==" | "!=" => 3,
        "<" | ">" | "<=" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" | "%" => 6,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn messages_stay_on_one_line() {
        assert_eq!(super::escape("bad \"a\nb\"\t"), "bad \"a\\nb\"\\t");
        assert_eq!(
            super::escape("unexpected \n12 here"),
            "unexpected end of line here"
        );
    }
}
