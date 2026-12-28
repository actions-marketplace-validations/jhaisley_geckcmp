//! Extraction and loading of the game's script command tables.
//!
//! Nothing here ships game data: `extract_geck` reads the command table out of the user's own
//! `Geck.exe`, and the result is written to the gitignored `local/` folder.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub mod pe;

#[cfg(windows)]
pub mod live;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Param {
    /// The parameter's label in the editor (often the type name, e.g. "ObjectReferenceID").
    pub label: String,
    /// Parameter type id (0x00 string ... 0x45; 0x100 NVSE array).
    pub type_id: u32,
    pub optional: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub short_name: String,
    pub opcode: u32,
    pub needs_parent: u16,
    pub params: Vec<Param>,
    /// Address of the command's compile handler in Geck.exe. Commands sharing the default
    /// handler compile their arguments the standard way; others need special handling.
    pub parse_va: u32,
    /// Usable inside expressions and conditions (the command has an evaluator).
    pub has_eval: bool,
    pub flags: u32,
    /// How the command's arguments compile, independent of load addresses.
    #[serde(default)]
    pub parse: ParseKind,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ParseKind {
    /// The GECK's own argument compiler.
    #[default]
    Vanilla,
    /// xNVSE's standard argument compiler (format strings, NVSE parameter types).
    Nvse,
    /// xNVSE's expression compiler (`let`, `eval`, `ar_*` arguments).
    Expression,
    /// A command-specific compiler; holds the name of the first command found using it.
    Special(String),
}

impl Tables {
    /// Tag every command with its parse kind, using commands with known compilers as anchors
    /// (handler addresses move between sessions; the anchors do not).
    pub fn classify_parsers(&mut self) {
        let va_of = |name: &str| {
            self.script
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(name))
                .map(|c| c.parse_va)
        };
        let vanilla = self.default_parse_va;
        let nvse = va_of("GetGameRestarted");
        let expression = va_of("ar_Size");
        let mut first_user: std::collections::HashMap<u32, String> = Default::default();
        for c in &self.script {
            first_user
                .entry(c.parse_va)
                .or_insert_with(|| c.name.clone());
        }
        for c in &mut self.script {
            c.parse = if c.parse_va == vanilla {
                ParseKind::Vanilla
            } else if Some(c.parse_va) == nvse {
                ParseKind::Nvse
            } else if Some(c.parse_va) == expression {
                ParseKind::Expression
            } else {
                ParseKind::Special(first_user[&c.parse_va].clone())
            };
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tables {
    /// Where the data came from (file name and size), for the user's reference.
    pub source: String,
    /// The compile handler most vanilla commands share.
    pub default_parse_va: u32,
    pub console: Vec<Command>,
    pub script: Vec<Command>,
    /// Begin block types (opcode = event code).
    #[serde(default)]
    pub blocks: Vec<Command>,
    /// Address of the block table in Geck.exe.
    #[serde(default)]
    pub blocks_va: u32,
    /// Named values per parameter type (actor values, animation groups...), by index.
    #[serde(default)]
    pub enums: std::collections::BTreeMap<u32, Vec<String>>,
}

impl Tables {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading {} (run `geckcmp extract` first)", path.display()))?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

const ENTRY: usize = 0x28;

/// Read one 0x28-byte command entry at file offset `o`, if it looks valid.
fn read_entry(pe: &pe::Pe, o: usize) -> Option<Command> {
    let b = pe.bytes.get(o..o + ENTRY)?;
    let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let name = pe.cstr(u32_at(0x00))?;
    if name.is_empty() || name.len() > 80 || name.contains(' ') {
        return None;
    }
    let short_name = if u32_at(0x04) == 0 {
        String::new()
    } else {
        pe.cstr(u32_at(0x04)).unwrap_or_default()
    };
    let num_params = u16::from_le_bytes([b[0x12], b[0x13]]) as usize;
    if num_params > 32 {
        return None;
    }
    let params_va = u32_at(0x14);
    let mut params = Vec::with_capacity(num_params);
    for i in 0..num_params {
        let pva = params_va.checked_add((i * 12) as u32)?;
        let label = pe.cstr(pe.u32_va(pva)?).unwrap_or_default();
        let type_id = pe.u32_va(pva + 4)?;
        let optional = pe.u32_va(pva + 8)? != 0;
        if type_id > 0x200 {
            return None;
        }
        params.push(Param {
            label,
            type_id,
            optional,
        });
    }
    Some(Command {
        name,
        short_name,
        opcode: u32_at(0x08),
        needs_parent: u16::from_le_bytes([b[0x10], b[0x11]]),
        params,
        parse_va: u32_at(0x1C),
        has_eval: u32_at(0x20) != 0,
        flags: u32_at(0x24),
        parse: Default::default(),
    })
}

/// Find a run of consecutive command entries starting at `first_opcode`, scanning the file.
fn find_table(pe: &pe::Pe, first_opcode: u32) -> Result<Vec<Command>> {
    Ok(find_table_at(pe, first_opcode)?.0)
}

/// Like `find_table`, also returning the file offset of the first entry.
fn find_table_at(pe: &pe::Pe, first_opcode: u32) -> Result<(Vec<Command>, usize)> {
    let needle = first_opcode.to_le_bytes();
    let mut best: Vec<Command> = Vec::new();
    let mut best_at = 0;
    let mut at = 8;
    while let Some(rel) = pe.bytes[at..].windows(4).position(|w| w == needle) {
        let hit = at + rel;
        at = hit + 1;
        if hit % 4 != 0 {
            continue;
        }
        let start = hit - 8; // opcode sits at +0x08 of an entry
        let mut table = Vec::new();
        let mut o = start;
        while let Some(cmd) = read_entry(pe, o) {
            if cmd.opcode != first_opcode + table.len() as u32 {
                break;
            }
            table.push(cmd);
            o += ENTRY;
        }
        if table.len() > best.len() {
            best = table;
            best_at = start;
        }
    }
    if best.len() < 16 {
        bail!("no command table starting at opcode {first_opcode:#06X} found");
    }
    Ok((best, best_at))
}

/// Extract the vanilla console (0x0100+) and script (0x1000+) command tables from Geck.exe.
pub fn extract_geck(path: impl AsRef<Path>) -> Result<Tables> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let size = bytes.len();
    let pe = pe::Pe::parse(bytes)?;
    let console = find_table(&pe, 0x0100)?;
    let script = find_table(&pe, 0x1000)?;
    // the Begin block types share the entry layout, with opcodes 0x00.. (GameMode first)
    let (blocks, blocks_at) = find_table_at(&pe, 0x0000)?;
    let blocks_va = pe
        .va_of(blocks_at)
        .context("block table outside any section")?;
    // the default compile handler is the most common one in the script table
    let mut counts = std::collections::HashMap::new();
    for c in &script {
        *counts.entry(c.parse_va).or_insert(0usize) += 1;
    }
    let default_parse_va = counts
        .into_iter()
        .max_by_key(|&(_, n)| n)
        .map(|(va, _)| va)
        .unwrap_or_default();
    let mut tables = Tables {
        source: format!(
            "{} ({size} bytes)",
            path.file_name().unwrap_or_default().to_string_lossy()
        ),
        default_parse_va,
        console,
        script,
        blocks,
        blocks_va,
        enums: Default::default(),
    };
    tables.enums = extract_enums(&pe)?;
    tables.classify_parsers();
    Ok(tables)
}

/// Parameter types whose arguments are names stored as an index, with a few known entries used
/// to find each name table in Geck.exe: (index, name).
/// (parameter type, what it names, known (index, name) entries)
type EnumSeed = (u32, &'static str, &'static [(usize, &'static str)]);

const ENUM_SEEDS: &[EnumSeed] = &[
    (
        0x05,
        "actor value",
        &[(0, "Aggression"), (5, "Strength"), (40, "Science")],
    ),
    (0x0A, "animation group", &[(4, "Backward"), (6, "Right")]),
    (
        0x37,
        "critical stage",
        &[(2, "GooEnd"), (3, "DisintegrateStart")],
    ),
    (
        0x29,
        "miscellaneous stat",
        &[(1, "Locations Discovered"), (10, "Times Addicted")],
    ),
];

fn extract_enums(pe: &pe::Pe) -> Result<std::collections::BTreeMap<u32, Vec<String>>> {
    let mut out = std::collections::BTreeMap::new();
    for (type_id, what, seeds) in ENUM_SEEDS {
        let names = find_name_table(pe, seeds)
            .or_else(|| find_init_calls(pe, seeds))
            .with_context(|| format!("no {what} name table found in Geck.exe"))?;
        out.insert(*type_id, names);
    }
    // the sex parameter has two fixed values
    out.insert(0x12, vec!["Male".to_string(), "Female".to_string()]);
    Ok(out)
}

/// Find an array of name pointers (any stride up to 0x40 bytes) holding all `seeds` at their
/// indices, and read it from index 0 until the pointers stop being names.
fn find_name_table(pe: &pe::Pe, seeds: &[(usize, &str)]) -> Option<Vec<String>> {
    let (first_idx, first) = seeds[0];
    let mut needle = vec![0u8];
    needle.extend(first.as_bytes());
    needle.push(0);
    let mut from = 0;
    while let Some(rel) = pe.bytes[from..]
        .windows(needle.len())
        .position(|w| w == needle)
    {
        let str_off = from + rel + 1;
        from = str_off;
        let Some(str_va) = pe.va_of(str_off) else {
            continue;
        };
        let ptr = str_va.to_le_bytes();
        let mut pfrom = 0;
        while let Some(prel) = pe.bytes[pfrom..].windows(4).position(|w| w == ptr) {
            let pp = pfrom + prel;
            pfrom = pp + 1;
            for stride in (4..=0x40).step_by(4) {
                let Some(base) = pp.checked_sub(first_idx * stride) else {
                    continue;
                };
                let name_at = |i: usize| {
                    let o = base + i * stride;
                    let va = u32::from_le_bytes(pe.bytes.get(o..o + 4)?.try_into().ok()?);
                    pe.cstr(va)
                };
                if seeds
                    .iter()
                    .all(|(i, n)| name_at(*i).is_some_and(|s| s.eq_ignore_ascii_case(n)))
                {
                    let mut names = Vec::new();
                    // names are single words (or plain phrases when the seeds are); anything
                    // else is past the end of the table
                    let spaced = seeds.iter().any(|(_, n)| n.contains(' '));
                    let is_name = |n: &String| {
                        !n.is_empty()
                            && n.chars().all(|c| {
                                c.is_ascii_alphanumeric()
                                    || matches!(c, '_' | '-' | '\'')
                                    || (spaced && c == ' ')
                            })
                    };
                    while let Some(n) = name_at(names.len()).filter(is_name) {
                        if names.len() >= 1024 {
                            break;
                        }
                        names.push(n);
                    }
                    return Some(names);
                }
            }
        }
    }
    None
}

/// Find names registered in code as `push <name>; push <index>; call <init>` (how the editor
/// sets up actor values), using the seeds to identify the init function, and collect every
/// call to it into an index -> name table.
fn find_init_calls(pe: &pe::Pe, seeds: &[(usize, &str)]) -> Option<Vec<String>> {
    let b = &pe.bytes;
    // decode `68 imm32` (push name), then `6A imm8` or `68 imm32` (push index), then `E8 rel32`
    let at = |o: usize| -> Option<(String, usize, u32)> {
        if *b.get(o)? != 0x68 {
            return None;
        }
        let name = pe.cstr(u32::from_le_bytes(b.get(o + 1..o + 5)?.try_into().ok()?))?;
        let (index, call) = match *b.get(o + 5)? {
            0x6A => (*b.get(o + 6)? as usize, o + 7),
            0x68 => (
                u32::from_le_bytes(b.get(o + 6..o + 10)?.try_into().ok()?) as usize,
                o + 10,
            ),
            _ => return None,
        };
        if *b.get(call)? != 0xE8 {
            return None;
        }
        let rel = i32::from_le_bytes(b.get(call + 1..call + 5)?.try_into().ok()?);
        let target = (pe.va_of(call)? as i64 + 5 + rel as i64) as u32;
        Some((name, index, target))
    };
    // the init function: the call target after the first seed's push, with the seed's index
    let (first_idx, first) = seeds[0];
    let target = (0..b.len()).find_map(|o| match at(o) {
        Some((n, i, t)) if i == first_idx && n.eq_ignore_ascii_case(first) => Some(t),
        _ => None,
    })?;
    let mut by_index = std::collections::BTreeMap::new();
    for o in 0..b.len() {
        if let Some((n, i, t)) = at(o) {
            if t == target && i < 1024 {
                by_index.entry(i).or_insert(n);
            }
        }
    }
    if !seeds
        .iter()
        .all(|(i, n)| by_index.get(i).is_some_and(|s| s.eq_ignore_ascii_case(n)))
    {
        return None;
    }
    let len = by_index.keys().max()? + 1;
    Some(
        (0..len)
            .map(|i| by_index.get(&i).cloned().unwrap_or_default())
            .collect(),
    )
}
