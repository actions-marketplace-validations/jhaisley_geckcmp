//! Compare geckcmp's output with the GECK's for every compiled script in a plugin.

use crate::env::{subrecord_vars, Env};
use crate::{compile_with, Prior, RefEntry};
use geckcmp_esp::{Record, Subrecord};

#[derive(Debug)]
pub enum Outcome {
    Match,
    /// Our compiler rejected the source.
    CompileError(String),
    /// Compiled, but some part differs; `what` names the first differing part.
    Mismatch {
        what: String,
        detail: String,
    },
}

#[derive(Debug)]
pub struct Report {
    pub editor_id: String,
    pub form_id: u32,
    pub outcome: Outcome,
}

fn u32le(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .unwrap_or(0)
}

/// Split bytecode into statements (a `1C 00 idx` reference prefix stays with its command).
pub(crate) fn statements(code: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 <= code.len() {
        let op = u16::from_le_bytes([code[p], code[p + 1]]);
        let start = p;
        if op == 0x1C && p + 8 <= code.len() {
            p += 4;
        }
        let len = u16::from_le_bytes([code[p + 2], code[p + 3]]) as usize;
        p = (p + 4 + len).min(code.len());
        out.push(&code[start..p]);
    }
    out
}

/// A statement with a Begin block's length field zeroed: the length only echoes the rest of
/// the block, so it changes whenever any line in the block does.
fn without_block_length(stmt: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if stmt.len() >= 10 && stmt[0] == 0x10 && stmt[1] == 0 {
        let mut s = stmt.to_vec();
        s[6..10].fill(0);
        s.into()
    } else {
        stmt.into()
    }
}

/// How alike two pieces of bytecode are: the statements they have in common, in order (longest
/// common subsequence, so an inserted line costs one statement, not every one after it), then
/// the statements equal at the same position. Begin block lengths are ignored.
pub(crate) fn shared_statements(a: &[u8], b: &[u8]) -> (usize, usize) {
    let a: Vec<_> = statements(a)
        .into_iter()
        .map(without_block_length)
        .collect();
    let b: Vec<_> = statements(b)
        .into_iter()
        .map(without_block_length)
        .collect();
    let in_place = a.iter().zip(&b).filter(|(x, y)| x == y).count();
    let mut row = vec![0usize; b.len() + 1];
    for x in &a {
        let mut diag = 0;
        for (j, y) in b.iter().enumerate() {
            let up = row[j + 1];
            row[j + 1] = if x == y { diag + 1 } else { up.max(row[j]) };
            diag = up;
        }
    }
    (row[b.len()], in_place)
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first statement that differs (ignoring Begin block lengths, which only echo later
/// differences), or the first differing byte.
fn first_diff(a: &[u8], b: &[u8]) -> String {
    let (sa, sb) = (statements(a), statements(b));
    for (i, (x, y)) in sa.iter().zip(&sb).enumerate() {
        let begin = x.len() >= 10 && x[0] == 0x10 && x[1] == 0;
        let same = if begin && x.len() == y.len() {
            x[..6] == y[..6] && x[10..] == y[10..]
        } else {
            x == y
        };
        if !same {
            return format!(
                "statement {i} of {}/{}: ours [{}] geck [{}]",
                sa.len(),
                sb.len(),
                hex(x),
                hex(y)
            );
        }
    }
    first_byte_diff(a, b)
}

fn first_byte_diff(a: &[u8], b: &[u8]) -> String {
    let i = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    let lo = i.saturating_sub(8);
    let show = |v: &[u8]| {
        v[lo.min(v.len())..(i + 12).min(v.len())]
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "at byte {i} (len {} vs {}): ours [{}] geck [{}]",
        a.len(),
        b.len(),
        show(a),
        show(b)
    )
}

/// Verify one script record. `to_target` maps the record's SCRO FormIDs to the load order's
/// index space (identity when verifying the load order's target file itself).
pub fn verify_record(
    rec: &Record,
    env: &dyn Env,
    to_target: &dyn Fn(u32) -> u32,
) -> Option<Report> {
    let subs = rec.subrecords().ok()?;
    let editor_id = subs
        .iter()
        .find(|s| &s.sig == b"EDID")
        .map(|s| s.zstring())
        .unwrap_or_default();
    verify_subs(editor_id, rec.form_id, &subs, env, to_target, false)
}

/// Verify each embedded script in a record (terminal menu items, dialogue results...), named
/// `EDID[n]` by its place in the record.
pub fn verify_embedded(rec: &Record, env: &dyn Env, to_target: &dyn Fn(u32) -> u32) -> Vec<Report> {
    let Ok(subs) = rec.subrecords() else {
        return Vec::new();
    };
    let editor_id = subs
        .iter()
        .find(|s| &s.sig == b"EDID")
        .map(|s| s.zstring())
        .unwrap_or_default();
    crate::embedded::blocks(&subs)
        .into_iter()
        .enumerate()
        .filter(|(_, b)| crate::embedded::source(&subs[b.clone()]).is_some())
        .filter_map(|(n, b)| {
            verify_subs(
                format!("{editor_id}[{n}]"),
                rec.form_id,
                &subs[b],
                env,
                to_target,
                true,
            )
        })
        .collect()
}

fn verify_subs(
    editor_id: String,
    form_id: u32,
    subs: &[Subrecord],
    env: &dyn Env,
    to_target: &dyn Fn(u32) -> u32,
    result_script: bool,
) -> Option<Report> {
    let get = |sig: &[u8; 4]| subs.iter().find(|s| &s.sig == sig).map(|s| s.data.clone());
    let source = get(b"SCTX")?;
    let schr = get(b"SCHR").unwrap_or_default();
    let scda = get(b"SCDA").unwrap_or_default();
    let vars = subrecord_vars(subs);
    let geck_refs: Vec<RefEntry> = subs
        .iter()
        .filter_map(|s| match &s.sig {
            b"SCRO" => Some(RefEntry::Form(to_target(u32le(&s.data, 0)))),
            b"SCRV" => Some(RefEntry::Var(u32le(&s.data, 0))),
            _ => None,
        })
        .collect();
    let prior = Prior {
        vars: vars
            .iter()
            .map(|v| (v.name.clone(), v.index, v.type_byte))
            .collect(),
        last_index: u32le(&schr, 12),
        refs: geck_refs.clone(),
        code: scda.clone(),
    };
    let text: String = source.iter().map(|&b| b as char).collect();
    let report = |outcome| {
        Some(Report {
            editor_id: editor_id.clone(),
            form_id,
            outcome,
        })
    };
    let opts = crate::Options { result_script };
    let out = match compile_with(&text, env, &prior, &opts) {
        Ok(o) => o,
        Err(e) => return report(Outcome::CompileError(e.to_string())),
    };
    if out.code != scda {
        let refs_note = if out.refs != geck_refs {
            format!("; refs ours {:x?} geck {:x?}", out.refs, geck_refs)
        } else {
            String::new()
        };
        return report(Outcome::Mismatch {
            what: if out.refs != geck_refs && out.code.len() == scda.len() {
                "bytecode (reference order)".into()
            } else {
                "bytecode".into()
            },
            detail: first_diff(&out.code, &scda) + &refs_note,
        });
    }
    let mut ours: Vec<(u32, String, u8)> = out
        .vars
        .iter()
        .map(|v| (v.index, v.name.to_lowercase(), v.type_byte))
        .collect();
    let mut geck: Vec<(u32, String, u8)> = vars
        .iter()
        .map(|v| (v.index, v.name.to_lowercase(), v.type_byte))
        .collect();
    // xEdit saves local variables sorted by index, the GECK in declaration order; the game
    // finds them by index, so the order carries no meaning
    ours.sort();
    geck.sort();
    if ours != geck {
        return report(Outcome::Mismatch {
            what: "variables".into(),
            detail: format!("ours {ours:?} geck {geck:?}"),
        });
    }
    if out.refs != geck_refs {
        return report(Outcome::Mismatch {
            what: "references".into(),
            detail: format!("ours {:x?} geck {:x?}", out.refs, geck_refs),
        });
    }
    let header = (out.refs.len() as u32, out.code.len() as u32, out.last_index);
    let geck_header = (u32le(&schr, 4), u32le(&schr, 8), u32le(&schr, 12));
    if header != geck_header {
        return report(Outcome::Mismatch {
            what: "header".into(),
            detail: format!("(refs, size, last var) ours {header:?} geck {geck_header:?}"),
        });
    }
    report(Outcome::Match)
}
