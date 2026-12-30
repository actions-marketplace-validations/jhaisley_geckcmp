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
    /// Earlier commands of the same name that `command`'s replaced (two plugins, or two
    /// versions, registering one name).
    fn shadowed(&self, _name: &str) -> Vec<&Command> {
        Vec::new()
    }
    fn block(&self, name: &str) -> Option<&Command>;
    fn form(&self, editor_id: &str) -> Option<Form>;
    /// Every form with this EditorID, when several files define one (the last is `form`'s).
    fn forms(&self, editor_id: &str) -> Vec<Form> {
        self.form(editor_id).into_iter().collect()
    }
    /// An existing record by FormID (in the target's index space).
    fn form_by_id(&self, form_id: u32) -> Option<Form>;
    /// Variables of the script attached to a quest or to a reference's base object.
    fn script_vars(&self, form_id: u32) -> Option<Vec<Var>>;
    /// The base object of a placed reference (REFR, ACHR, ACRE); None for any other form.
    fn base_form(&self, _form_id: u32) -> Option<u32> {
        None
    }
    /// The record signature of a form (`NPC_`, `MISC`, `REFR`...), for checking a command's
    /// argument against its parameter type. None when unknown: then nothing is checked.
    fn form_sig(&self, _form_id: u32) -> Option<[u8; 4]> {
        None
    }
    /// The record header flags of a form's winning record. None when unknown.
    fn form_flags(&self, _form_id: u32) -> Option<u32> {
        None
    }
    /// Where a form comes from and what it is called, for error messages. None when unknown.
    fn form_origin(&self, _form_id: u32) -> Option<FormOrigin> {
        None
    }
    /// Index of a named value (actor value, animation group...) for a parameter type.
    fn enum_value(&self, type_id: u32, name: &str) -> Option<u16>;
}

/// The file holding a form's winning record and its EditorID, if it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormOrigin {
    pub file: String,
    pub editor_id: Option<String>,
}

/// An Env that picks the command a record was compiled with when xNVSE has since replaced it:
/// the old one stays as `Name_OLD` (CallAfterSeconds was 0x1622, now 0x1641), or, for a JIP LN
/// command xNVSE took the name of, as `JIP_Name` (xNVSE 6.4.6 added `ar_Cat` at 0x167E and
/// renamed JIP's at 0x22C0), or as an earlier command of the same name (SetLinkedReference is
/// at 0x2281 and 0x2634). A record whose bytecode has the old opcode but not the new one was
/// compiled with the old.
pub struct Versioned<'a> {
    inner: &'a dyn Env,
    code: &'a [u8],
}

impl<'a> Versioned<'a> {
    pub fn new(inner: &'a dyn Env, code: &'a [u8]) -> Self {
        Self { inner, code }
    }

    fn uses(&self, cmd: &Command) -> bool {
        let op = u16::try_from(cmd.opcode).unwrap_or(0).to_le_bytes();
        self.code.windows(2).any(|w| w == op)
    }
}

impl Env for Versioned<'_> {
    fn command(&self, name: &str) -> Option<&Command> {
        let cmd = self.inner.command(name)?;
        if self.uses(cmd) {
            return Some(cmd);
        }
        [format!("{name}_OLD"), format!("JIP_{name}")]
            .iter()
            .filter_map(|n| self.inner.command(n))
            .chain(self.inner.shadowed(name))
            .find(|old| old.opcode != cmd.opcode && self.uses(old))
            .or(Some(cmd))
    }
    fn shadowed(&self, name: &str) -> Vec<&Command> {
        self.inner.shadowed(name)
    }
    fn block(&self, name: &str) -> Option<&Command> {
        self.inner.block(name)
    }
    fn form(&self, editor_id: &str) -> Option<Form> {
        self.inner.form(editor_id)
    }
    fn forms(&self, editor_id: &str) -> Vec<Form> {
        self.inner.forms(editor_id)
    }
    fn form_by_id(&self, form_id: u32) -> Option<Form> {
        self.inner.form_by_id(form_id)
    }
    fn script_vars(&self, form_id: u32) -> Option<Vec<Var>> {
        self.inner.script_vars(form_id)
    }
    fn base_form(&self, form_id: u32) -> Option<u32> {
        self.inner.base_form(form_id)
    }
    fn form_sig(&self, form_id: u32) -> Option<[u8; 4]> {
        self.inner.form_sig(form_id)
    }
    fn form_origin(&self, form_id: u32) -> Option<FormOrigin> {
        self.inner.form_origin(form_id)
    }
    fn form_flags(&self, form_id: u32) -> Option<u32> {
        self.inner.form_flags(form_id)
    }
    fn enum_value(&self, type_id: u32, name: &str) -> Option<u16> {
        self.inner.enum_value(type_id, name)
    }
}

/// A placed reference's record flag: persistent (the game keeps it loaded).
pub const FLAG_PERSISTENT: u32 = 0x400;

/// The player reference: hardcoded in the game, not a record in any master.
pub const PLAYER_REF: u32 = 0x14;

pub struct Project<'a> {
    pub load_order: &'a LoadOrder,
    commands: HashMap<String, Command>,
    shadowed: HashMap<String, Vec<Command>>,
    blocks: HashMap<String, Command>,
    enums: HashMap<u32, HashMap<String, u16>>,
}

impl<'a> Project<'a> {
    pub fn new(tables: &Tables, load_order: &'a LoadOrder) -> Self {
        let mut commands: HashMap<String, Command> = HashMap::new();
        let mut shadowed: HashMap<String, Vec<Command>> = HashMap::new();
        for c in tables.script.iter().filter(|c| !c.name.is_empty()) {
            // a later command of the same name replaces an earlier one (two plugins both
            // register SetLinkedRef; scripts compiled with both use the later), and the
            // earlier is kept for records compiled with it
            for key in [&c.name, &c.short_name]
                .into_iter()
                .filter(|k| !k.is_empty())
            {
                let key = key.to_lowercase();
                if let Some(old) = commands.insert(key.clone(), c.clone()) {
                    if old.opcode != c.opcode {
                        shadowed.entry(key).or_default().push(old);
                    }
                }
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
            shadowed,
            blocks,
            enums,
        }
    }
}

/// Variables of a script record (SLSD + SCVR pairs).
pub fn record_vars(rec: &geckcmp_esp::Record) -> Option<Vec<Var>> {
    Some(subrecord_vars(&rec.subrecords().ok()?))
}

/// Variables in a run of subrecords (a script record's, or one embedded script's).
pub fn subrecord_vars(subs: &[geckcmp_esp::Subrecord]) -> Vec<Var> {
    let mut vars: Vec<Var> = Vec::new();
    let mut pending: Option<(u32, u8)> = None;
    for s in subs {
        match &s.sig {
            b"SLSD" if s.data.len() >= 17 => {
                pending = Some((
                    u32::from_le_bytes(s.data[..4].try_into().unwrap()),
                    s.data[16],
                ));
            }
            b"SCVR" => {
                if let Some((index, flags)) = pending.take() {
                    vars.push(Var {
                        name: s.zstring(),
                        index,
                        // 0/1 from a classic declaration, the xNVSE type from a newer one
                        kind: match flags {
                            1 => VarKind::Int,
                            2 => VarKind::String,
                            3 => VarKind::Array,
                            4 => VarKind::Ref,
                            _ => VarKind::Float,
                        },
                        type_byte: flags,
                    });
                }
            }
            _ => {}
        }
    }
    // SLSD only says integer or not; the declarations in the source give the full kind
    if let Some(src) = subs
        .iter()
        .find(|s| &s.sig == b"SCTX")
        .map(|s| s.data.iter().map(|&b| b as char).collect::<String>())
    {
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
    vars
}

impl Env for Project<'_> {
    fn command(&self, name: &str) -> Option<&Command> {
        self.commands.get(&name.to_lowercase())
    }

    fn shadowed(&self, name: &str) -> Vec<&Command> {
        self.shadowed
            .get(&name.to_lowercase())
            .map(|v| v.iter().collect())
            .unwrap_or_default()
    }

    fn block(&self, name: &str) -> Option<&Command> {
        self.blocks.get(&name.to_lowercase())
    }

    fn form(&self, editor_id: &str) -> Option<Form> {
        let lower = editor_id.to_ascii_lowercase();
        if lower == "player" || lower == "playerref" {
            return Some(Form {
                form_id: PLAYER_REF,
                kind: FormKind::Other,
            });
        }
        let f = self.load_order.lookup(editor_id)?;
        Some(form_of(f.form_id, f.sig))
    }

    fn forms(&self, editor_id: &str) -> Vec<Form> {
        let all = self.load_order.lookup_all(editor_id);
        if all.is_empty() {
            return self.form(editor_id).into_iter().collect();
        }
        all.iter().map(|f| form_of(f.form_id, f.sig)).collect()
    }

    fn form_by_id(&self, form_id: u32) -> Option<Form> {
        Some(form_of(form_id, self.load_order.record(form_id)?.sig))
    }

    fn script_vars(&self, form_id: u32) -> Option<Vec<Var>> {
        let lo = self.load_order;
        let (file, rec) = lo.record_in(form_id)?;
        let subs = rec.subrecords().ok()?;
        let fid_of = |sig: &[u8; 4]| {
            subs.iter()
                .find(|s| &s.sig == sig && s.data.len() >= 4)
                .and_then(|s| {
                    lo.to_target(file, u32::from_le_bytes(s.data[..4].try_into().unwrap()))
                })
        };
        let script = match &rec.sig {
            b"REFR" | b"ACHR" | b"ACRE" => {
                let base = fid_of(b"NAME")?;
                let (bfile, brec) = lo.record_in(base)?;
                let bsubs = brec.subrecords().ok()?;
                let s = bsubs
                    .iter()
                    .find(|s| &s.sig == b"SCRI" && s.data.len() >= 4)?;
                lo.to_target(bfile, u32::from_le_bytes(s.data[..4].try_into().unwrap()))?
            }
            _ => fid_of(b"SCRI")?,
        };
        record_vars(lo.record(script)?)
    }

    fn base_form(&self, form_id: u32) -> Option<u32> {
        let lo = self.load_order;
        let (file, rec) = lo.record_in(form_id)?;
        if !matches!(&rec.sig, b"REFR" | b"ACHR" | b"ACRE") {
            return None;
        }
        let subs = rec.subrecords().ok()?;
        let name = subs
            .iter()
            .find(|s| &s.sig == b"NAME" && s.data.len() >= 4)?;
        lo.to_target(file, u32::from_le_bytes(name.data[..4].try_into().unwrap()))
    }

    fn form_sig(&self, form_id: u32) -> Option<[u8; 4]> {
        if form_id == PLAYER_REF {
            // hardcoded in the game: a placed actor whose base is the player NPC_ (0x7)
            return Some(*b"ACHR");
        }
        Some(self.load_order.record(form_id)?.sig)
    }

    fn form_flags(&self, form_id: u32) -> Option<u32> {
        Some(self.load_order.record(form_id)?.flags)
    }

    fn form_origin(&self, form_id: u32) -> Option<FormOrigin> {
        let (file, rec) = self.load_order.record_in(form_id)?;
        Some(FormOrigin {
            file: self.load_order.files[file].0.clone(),
            editor_id: rec.editor_id().ok().flatten(),
        })
    }

    fn enum_value(&self, type_id: u32, name: &str) -> Option<u16> {
        self.enums.get(&type_id)?.get(&name.to_lowercase()).copied()
    }
}

fn form_of(form_id: u32, sig: [u8; 4]) -> Form {
    Form {
        form_id,
        kind: if &sig == b"GLOB" {
            FormKind::Global
        } else {
            FormKind::Other
        },
    }
}

/// A FormID written as 6 to 8 hex digits (`0010AF14`, `15F316`). Shorter text is never read as
/// one, so names like `f` or numbers like `20` stay what they are.
pub fn hex_form_id(text: &str) -> Option<u32> {
    if !(6..=8).contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(text, 16).ok()
}
