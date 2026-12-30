//! Turn compiled output into a script record's subrecords, keeping what the GECK keeps.

use crate::env::{subrecord_vars, Env};
use crate::{compile, compile_with, Compiled, Prior, RefEntry};
use geckcmp_esp::{Record, Subrecord};

fn u32le(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .unwrap_or(0)
}

/// What the record holds now, as the starting point for numbering.
pub fn prior_of(subs: &[Subrecord]) -> Prior {
    let schr = subs
        .iter()
        .find(|s| &s.sig == b"SCHR")
        .map(|s| s.data.clone())
        .unwrap_or_default();
    Prior {
        vars: subrecord_vars(subs)
            .into_iter()
            .map(|v| (v.name, v.index, v.type_byte))
            .collect(),
        last_index: u32le(&schr, 12),
        refs: subs
            .iter()
            .filter_map(|s| match &s.sig {
                b"SCRO" => Some(RefEntry::Form(u32le(&s.data, 0))),
                b"SCRV" => Some(RefEntry::Var(u32le(&s.data, 0))),
                _ => None,
            })
            .collect(),
        code: subs
            .iter()
            .find(|s| &s.sig == b"SCDA")
            .map(|s| s.data.clone())
            .unwrap_or_default(),
    }
}

/// The record's subrecords after compiling `source` into it. EDID and the script type/flags in
/// SCHR are kept; everything else is rebuilt.
pub fn script_subrecords(old: &[Subrecord], source: &str, out: &Compiled) -> Vec<Subrecord> {
    let old_schr = old
        .iter()
        .find(|s| &s.sig == b"SCHR")
        .map(|s| s.data.clone())
        .unwrap_or_else(|| vec![0; 20]);
    let mut schr = Vec::with_capacity(20);
    schr.extend_from_slice(old_schr.get(0..4).unwrap_or(&[0; 4]));
    schr.extend_from_slice(&(out.refs.len() as u32).to_le_bytes());
    schr.extend_from_slice(&(out.code.len() as u32).to_le_bytes());
    schr.extend_from_slice(&out.last_index.to_le_bytes());
    // script type (u16) and flags (u16) stay as they were; a new record is an enabled object
    match old_schr.get(16..20) {
        Some(tail) => schr.extend_from_slice(tail),
        None => schr.extend_from_slice(&[0, 0, 1, 0]),
    }
    let mut subs = Vec::new();
    if let Some(edid) = old.iter().find(|s| &s.sig == b"EDID") {
        subs.push(edid.clone());
    }
    subs.push(Subrecord::new(b"SCHR", schr));
    subs.push(Subrecord::new(b"SCDA", out.code.clone()));
    // the GECK stores the source without a terminator, in the editor's 8-bit encoding
    subs.push(Subrecord::new(
        b"SCTX",
        source.chars().map(|c| c as u32 as u8).collect(),
    ));
    for v in &out.vars {
        let mut slsd = vec![0u8; 24];
        slsd[..4].copy_from_slice(&v.index.to_le_bytes());
        slsd[16] = v.type_byte;
        subs.push(Subrecord::new(b"SLSD", slsd));
        let mut name: Vec<u8> = v.name.chars().map(|c| c as u32 as u8).collect();
        name.push(0);
        subs.push(Subrecord::new(b"SCVR", name));
    }
    for r in &out.refs {
        subs.push(match r {
            RefEntry::Form(fid) => Subrecord::new(b"SCRO", fid.to_le_bytes().to_vec()),
            RefEntry::Var(idx) => Subrecord::new(b"SCRV", idx.to_le_bytes().to_vec()),
        });
    }
    subs
}

pub enum Change {
    /// Compiled output equals what the record holds.
    Unchanged,
    /// The record was rewritten.
    Rewritten,
}

/// A compile's warnings (likely mistakes) and info (worth knowing): (line, message).
#[derive(Clone, Debug, Default)]
pub struct Notes {
    pub warnings: Vec<(usize, String)>,
    pub info: Vec<(usize, String)>,
}

/// Compile `source` into `rec`. Only rewrites the record when the result differs.
/// `fresh` numbers variables and references from scratch, as for a never-compiled script.
/// Returns the compile's warnings and info with the change.
pub fn compile_into(
    rec: &mut Record,
    source: &str,
    env: &dyn Env,
    fresh: bool,
) -> Result<(Change, Notes), crate::Error> {
    let old = rec.subrecords().map_err(|e| crate::Error {
        line: 0,
        message: e.to_string(),
    })?;
    let prior = if fresh {
        Prior::default()
    } else {
        prior_of(&old)
    };
    let out = compile(source, env, &prior)?;
    let notes = Notes {
        warnings: out.warnings.clone(),
        info: out.info.clone(),
    };
    let new = script_subrecords(&old, source, &out);
    if same_script(&old, &new) {
        return Ok((Change::Unchanged, notes));
    }
    rec.set_subrecords(&new).map_err(|e| crate::Error {
        line: 0,
        message: e.to_string(),
    })?;
    Ok((Change::Rewritten, notes))
}

/// Equal apart from SLSD's unused bytes (uninitialized memory in GECK output), a trailing
/// terminator on SCTX (some tools add one) and the order of the local variables (xEdit sorts
/// them by index, the GECK keeps declaration order; the game finds them by index).
fn same_script(a: &[Subrecord], b: &[Subrecord]) -> bool {
    let norm = |subs: &[Subrecord]| {
        let mut rest = Vec::new();
        let mut vars = Vec::new();
        let mut i = 0;
        while i < subs.len() {
            let s = &subs[i];
            match &s.sig {
                // only the index (bytes 0..4) and type flag (byte 16) are real data
                b"SLSD" => {
                    let mut v = s.data.get(..4).unwrap_or(&s.data).to_vec();
                    v.extend(s.data.get(16..17).unwrap_or(&[]));
                    let name = subs
                        .get(i + 1)
                        .filter(|n| &n.sig == b"SCVR")
                        .map(|n| n.data.clone());
                    if name.is_some() {
                        i += 1;
                    }
                    vars.push((v, name));
                }
                b"SCTX" => {
                    rest.push((s.sig, s.data.strip_suffix(&[0]).unwrap_or(&s.data).to_vec()))
                }
                _ => rest.push((s.sig, s.data.clone())),
            }
            i += 1;
        }
        vars.sort();
        (rest, vars)
    };
    norm(a) == norm(b)
}

/// A result script (a menu item's, a dialogue line's, a quest stage's) is statements only: the
/// GECK gives it no `scn` line, no variables of its own and no Begin blocks. Text written for
/// one in a file is checked for that, since the compiler would take a whole script.
fn result_script_only(text: &str) -> Result<(), crate::Error> {
    for (i, line) in text.lines().enumerate() {
        let word = crate::lexer::strip_comment(line)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let what = match word.as_str() {
            "scn" | "scriptname" => "a `scn` line",
            "begin" | "end" => "Begin blocks",
            w if crate::VarKind::from_keyword(w).is_some() => "variables of its own",
            _ => continue,
        };
        return Err(crate::Error {
            line: i + 1,
            message: format!(
                "a result script can't have {what}: write just its statements (use a quest's \
                 variables, `set Quest.var to ...`)"
            ),
        });
    }
    Ok(())
}

/// Compile embedded scripts in `rec` (terminal menu items and the like). A script with source
/// text in `files` (by its index among the record's scripts) compiles from it, and the text
/// replaces the stored one; with `all`, the others compile from their stored text. Returns how
/// many were rewritten, and the warnings and info of the scripts compiled from `files` (each message
/// names its script); the record is only touched when one was rewritten.
pub fn compile_embedded_into(
    rec: &mut Record,
    env: &dyn Env,
    fresh: bool,
    files: &std::collections::HashMap<usize, String>,
    all: bool,
) -> Result<(usize, Notes), crate::Error> {
    let err = |m: String, n: usize| crate::Error {
        line: 0,
        message: format!("embedded script {n}: {m}"),
    };
    let old = rec.subrecords().map_err(|e| err(e.to_string(), 0))?;
    let mut new: Vec<Subrecord> = Vec::with_capacity(old.len());
    let mut at = 0;
    let mut changed = 0;
    let mut notes = Notes::default();
    for (n, block) in crate::embedded::blocks(&old).into_iter().enumerate() {
        new.extend_from_slice(&old[at..block.start]);
        at = block.end;
        let parts = &old[block.clone()];
        let stored = all.then(|| crate::embedded::source(parts)).flatten();
        let file = files.get(&n);
        if let Some(text) = file {
            result_script_only(text).map_err(|e| crate::Error {
                line: e.line,
                message: format!("embedded script {n}: {}", e.message),
            })?;
        }
        let Some(source) = file.cloned().or(stored) else {
            new.extend_from_slice(parts);
            continue;
        };
        let prior = if fresh {
            Prior::default()
        } else {
            prior_of(parts)
        };
        let opts = crate::Options {
            result_script: true,
        };
        let out = compile_with(&source, env, &prior, &opts).map_err(|e| crate::Error {
            line: e.line,
            message: format!("embedded script {n}: {}", e.message),
        })?;
        if file.is_some() {
            let named = |v: &[(usize, String)]| {
                v.iter()
                    .map(|(l, m)| (*l, format!("embedded script {n}: {m}")))
                    .collect::<Vec<_>>()
            };
            notes.warnings.extend(named(&out.warnings));
            notes.info.extend(named(&out.info));
        }
        let built = if out.code.is_empty() {
            // nothing but comments: the GECK writes an empty header and the text, no bytecode
            // and no references
            vec![
                Subrecord::new(b"SCHR", vec![0; 20]),
                Subrecord::new(b"SCTX", source.chars().map(|c| c as u32 as u8).collect()),
            ]
        } else {
            script_subrecords(parts, &source, &out)
        };
        if same_script(parts, &built) {
            new.extend_from_slice(parts);
        } else {
            new.extend(built);
            changed += 1;
        }
    }
    new.extend_from_slice(&old[at..]);
    if changed > 0 {
        rec.set_subrecords(&new)
            .map_err(|e| err(e.to_string(), 0))?;
    }
    Ok((changed, notes))
}

#[cfg(test)]
mod tests {
    #[test]
    fn variable_names_are_written_one_byte_per_char() {
        let out = crate::Compiled {
            vars: vec![crate::Var {
                name: "caf\u{e9}".into(),
                index: 1,
                kind: crate::VarKind::Int,
                type_byte: 1,
            }],
            ..Default::default()
        };
        let subs = super::script_subrecords(&[], "short caf\u{e9}", &out);
        let scvr = subs.iter().find(|s| &s.sig == b"SCVR").unwrap();
        assert_eq!(scvr.data, b"caf\xe9\0");
        // read back, the name is the same, so a recompile finds nothing to renumber
        let vars = crate::env::subrecord_vars(&subs);
        assert_eq!(vars[0].name, "caf\u{e9}");
    }

    #[test]
    fn result_scripts_are_statements_only() {
        assert!(super::result_script_only("set Q.x to 1 ; begin here").is_ok());
        for bad in ["scn Foo", "short x", "Begin GameMode", "\r\n  end"] {
            assert!(super::result_script_only(bad).is_err(), "{bad}");
        }
    }
}
