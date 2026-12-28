//! What the compiler resolves names against: commands and block types (the extracted tables),
//! forms and other scripts' variables (the plugin and its masters), and named values.

use crate::{Var, VarKind};
use geckcmp_esp::loadorder::LoadOrder;
use geckcmp_tables::{Command, Tables};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    Global,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    pub form_id: u32,
    pub kind: FormKind,
}

pub trait Env {
    fn command(&self, name: &str) -> Option<&Command>;
    fn block(&self, name: &str) -> Option<&Command>;
    fn form(&self, editor_id: &str) -> Option<Form>;
    /// Variables of the script attached to a quest or to a reference's base object.
    fn script_vars(&self, form_id: u32) -> Option<Vec<Var>>;
    /// Index of a named value (actor value, animation group...) for a parameter type.
    fn enum_value(&self, type_id: u32, name: &str) -> Option<u16>;
}

/// The player reference: hardcoded in the game, not a record in any master.
pub const PLAYER_REF: u32 = 0x14;

pub struct Project<'a> {
    pub load_order: &'a LoadOrder,
    commands: HashMap<String, Command>,
    blocks: HashMap<String, Command>,
    enums: HashMap<u32, HashMap<String, u16>>,
}

impl<'a> Project<'a> {
    pub fn new(tables: &Tables, load_order: &'a LoadOrder) -> Self {
        let mut commands = HashMap::new();
        for c in tables.script.iter().filter(|c| !c.name.is_empty()) {
            // first definition wins, as in the GECK's name lookup
            commands
                .entry(c.name.to_lowercase())
                .or_insert_with(|| c.clone());
            if !c.short_name.is_empty() {
                commands
                    .entry(c.short_name.to_lowercase())
                    .or_insert_with(|| c.clone());
            }
        }
        let mut blocks = HashMap::new();
        for b in tables.blocks.iter().filter(|b| !b.name.is_empty()) {
            blocks.insert(b.name.to_lowercase(), b.clone());
            if !b.short_name.is_empty() {
                blocks
                    .entry(b.short_name.to_lowercase())
                    .or_insert_with(|| b.clone());
            }
        }
        let enums = tables
            .enums
            .iter()
            .map(|(t, names)| {
                (
                    *t,
                    names
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| !n.is_empty())
                        .map(|(i, n)| (n.to_lowercase(), i as u16))
                        .collect(),
                )
            })
            .collect();
        Self {
            load_order,
            commands,
            blocks,
            enums,
        }
    }
}

/// Variables of a script record (SLSD + SCVR pairs).
pub fn record_vars(rec: &geckcmp_esp::Record) -> Option<Vec<Var>> {
    let subs = rec.subrecords().ok()?;
    let mut vars: Vec<Var> = Vec::new();
    let mut pending: Option<(u32, u8)> = None;
    for s in subs {
        match &s.sig {
            b"SLSD" if s.data.len() >= 17 => {
                pending = Some((u32::from_le_bytes(s.data[..4].try_into().ok()?), s.data[16]));
            }
            b"SCVR" => {
                if let Some((index, flags)) = pending.take() {
                    vars.push(Var {
                        name: s.zstring(),
                        index,
                        kind: if flags & 1 != 0 {
                            VarKind::Int
                        } else {
                            VarKind::Float
                        },
                    });
                }
            }
            _ => {}
        }
    }
    // SLSD only says integer or not; the declarations in the source give the full kind
    if let Some(src) = subs_text(rec) {
        for line in src.lines() {
            let mut words = crate::lexer::strip_comment(line).split_whitespace();
            if let (Some(kw), Some(name)) = (words.next(), words.next()) {
                if let Some(kind) = VarKind::from_keyword(kw) {
                    for v in vars
                        .iter_mut()
                        .filter(|v| v.name.eq_ignore_ascii_case(name))
                    {
                        v.kind = kind;
                    }
                }
            }
        }
    }
    Some(vars)
}

fn subs_text(rec: &geckcmp_esp::Record) -> Option<String> {
    let subs = rec.subrecords().ok()?;
    let s = subs.iter().find(|s| &s.sig == b"SCTX")?;
    Some(s.data.iter().map(|&b| b as char).collect())
}

impl Env for Project<'_> {
    fn command(&self, name: &str) -> Option<&Command> {
        self.commands.get(&name.to_lowercase())
    }

    fn block(&self, name: &str) -> Option<&Command> {
        self.blocks.get(&name.to_lowercase())
    }

    fn form(&self, editor_id: &str) -> Option<Form> {
        let lower = editor_id.to_lowercase();
        if lower == "player" || lower == "playerref" {
            return Some(Form {
                form_id: PLAYER_REF,
                kind: FormKind::Other,
            });
        }
        let f = self.load_order.lookup(editor_id)?;
        Some(Form {
            form_id: f.form_id,
            kind: if &f.sig == b"GLOB" {
                FormKind::Global
            } else {
                FormKind::Other
            },
        })
    }

    fn script_vars(&self, form_id: u32) -> Option<Vec<Var>> {
        let lo = self.load_order;
        let (file, rec) = lo.record_in(form_id)?;
        let subs = rec.subrecords().ok()?;
        let fid_of = |sig: &[u8; 4]| {
            subs.iter()
                .find(|s| &s.sig == sig && s.data.len() >= 4)
                .map(|s| lo.to_target(file, u32::from_le_bytes(s.data[..4].try_into().unwrap())))
        };
        let script = match &rec.sig {
            b"REFR" | b"ACHR" | b"ACRE" => {
                let base = fid_of(b"NAME")?;
                let (bfile, brec) = lo.record_in(base)?;
                let bsubs = brec.subrecords().ok()?;
                let s = bsubs
                    .iter()
                    .find(|s| &s.sig == b"SCRI" && s.data.len() >= 4)?;
                lo.to_target(bfile, u32::from_le_bytes(s.data[..4].try_into().unwrap()))
            }
            _ => fid_of(b"SCRI")?,
        };
        record_vars(lo.record(script)?)
    }

    fn enum_value(&self, type_id: u32, name: &str) -> Option<u16> {
        self.enums.get(&type_id)?.get(&name.to_lowercase()).copied()
    }
}
