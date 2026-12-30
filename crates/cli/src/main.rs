use anyhow::Result;
use std::process::ExitCode;

mod index;
mod newscripts;
use clap::{Parser, Subcommand};
use std::collections::HashMap;
use std::path::PathBuf;

const DEFAULT_GAME: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Fallout New Vegas";

/// Compile Fallout: New Vegas GECK-syntax scripts without the GECK.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build the local command tables from your own game install.
    Extract {
        /// The game folder (holding Geck.exe).
        #[arg(long, default_value = DEFAULT_GAME)]
        game: PathBuf,
        /// Where to write the tables (keep it out of version control).
        #[arg(long, default_value = "local/tables")]
        out: PathBuf,
        /// Also read the full table (NVSE and plugin commands) from a running GECK.
        #[arg(long)]
        live: bool,
        /// With --live: write all.json even if the running GECK disagrees with Geck.exe on
        /// disk about the vanilla commands (by default that is an error and nothing is written).
        #[arg(long, requires = "live")]
        allow_mismatch: bool,
    },
    /// Compile every script in a plugin and write the results into it.
    Compile {
        /// The plugin to compile into (rewritten in place unless --out is given).
        plugin: PathBuf,
        /// Folder of `<EditorID>.gek` sources; scripts without one compile from their stored text.
        /// `<Record>.<n>.gek` is the source of the record's embedded script n (as `verify`
        /// numbers them), where <Record> is its EditorID, or its FormID in hex when it has none.
        #[arg(long)]
        scripts: Option<PathBuf>,
        /// Folders to look for masters in (besides the plugin's own folder).
        #[arg(
            long,
            default_value = r"C:\Program Files (x86)\Steam\steamapps\common\Fallout New Vegas\Data"
        )]
        data: Vec<PathBuf>,
        /// Command tables (all.json from `extract --live`, else vanilla.json).
        #[arg(long)]
        tables: Option<PathBuf>,
        /// Also load this plugin, as the GECK loads every active file (repeatable). Only its
        /// records in a master's FormID space count. The pre-order packs are loaded when found.
        #[arg(long)]
        load: Vec<String>,
        /// Don't load the pre-order packs.
        #[arg(long)]
        no_packs: bool,
        /// Write the result here instead of replacing the plugin.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Compile and report, but write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Ignore existing variable and reference numbering (as for never-compiled scripts).
        #[arg(long, hide = true)]
        fresh: bool,
        /// Also compile the scripts embedded in other records (terminal menu-item results,
        /// dialogue results...) from their stored text. Embedded scripts with a source file
        /// in --scripts (`<Record>.<n>.gek`) compile from it either way.
        #[arg(long)]
        embedded: bool,
    },
    /// Write an index of masters: a copy of each holding only what compiling against it
    /// needs (EditorIDs, FormIDs, script variables), for a machine without the game.
    Index {
        /// The masters to index.
        #[arg(required = true)]
        masters: Vec<PathBuf>,
        /// The folder to write the indexes to, under the masters' own names.
        #[arg(long, default_value = "local/index")]
        out: PathBuf,
    },
    /// Compile every script in a plugin and compare with its GECK-compiled bytecode.
    Verify {
        /// The plugin (or master) whose scripts to check.
        plugin: PathBuf,
        /// Folders to look for masters in (besides the plugin's own folder).
        #[arg(
            long,
            default_value = r"C:\Program Files (x86)\Steam\steamapps\common\Fallout New Vegas\Data"
        )]
        data: Vec<PathBuf>,
        /// Command tables (all.json from `extract --live`, else vanilla.json).
        #[arg(long)]
        tables: Option<PathBuf>,
        /// Also load this plugin, as the GECK loads every active file (repeatable). Only its
        /// records in a master's FormID space count. The pre-order packs are loaded when found.
        #[arg(long)]
        load: Vec<String>,
        /// Don't load the pre-order packs.
        #[arg(long)]
        no_packs: bool,
        /// How many examples to print per failure kind.
        #[arg(long, default_value_t = 5)]
        show: usize,
        /// Only check scripts whose EditorID contains this text.
        #[arg(long)]
        only: Option<String>,
        /// Check the scripts embedded in other records (terminal menu-item results, dialogue
        /// results...) instead of the script records.
        #[arg(long)]
        embedded: bool,
    },
}

/// Exit codes: 0 success; 1 an error; 2 a usage error (clap's); 3 `verify` found scripts that fail
/// to compile or differ from their stored bytecode; 4 `verify` found no scripts to check.
const EXIT_ERROR: u8 = 1;
const EXIT_MISMATCH: u8 = 3;
const EXIT_NO_SCRIPTS: u8 = 4;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            // an error can quote names from the plugin
            eprintln!("Error: {}", sanitize(&format!("{e:#}")));
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Text from a plugin (EditorIDs, names) made safe to print: control characters, newlines
/// included, become `\xNN` escapes. A CI log treats a line starting `::error::` or similar as a
/// workflow command, so a plugin must not be able to start a line of its own.
fn sanitize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            let n = c as u32;
            if n <= 0xFF {
                out.push_str(&format!("\\x{n:02X}"));
            } else {
                out.push_str(&format!("\\u{{{n:X}}}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Create `dir`. When that creates a folder named `local`, put a `.gitignore` of `*` in it
/// (unless it has one), so tables extracted from the game never get committed from a project
/// that isn't geckcmp's own checkout.
pub(crate) fn create_output_dir(dir: &std::path::Path) -> Result<()> {
    let new_local = dir
        .ancestors()
        .filter(|a| !a.exists() && a.file_name().is_some_and(|n| n == "local"))
        .last()
        .map(|a| a.to_path_buf());
    std::fs::create_dir_all(dir)?;
    if let Some(local) = new_local {
        let ignore = local.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(ignore, "*\n")?;
        }
    }
    Ok(())
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Command::Extract {
            game,
            out,
            live,
            allow_mismatch,
        } => {
            let tables = geckcmp_tables::extract_geck(game.join("Geck.exe"))?;
            create_output_dir(&out)?;
            let path = out.join("vanilla.json");
            tables.save(&path)?;
            println!(
                "{}: {} block types, {} console commands, {} script commands (opcodes {:#06X}..={:#06X}), default parser {:#010X} -> {}",
                tables.source,
                tables.blocks.len(),
                tables.console.len(),
                tables.script.len(),
                tables.script.first().map_or(0, |c| c.opcode),
                tables.script.last().map_or(0, |c| c.opcode),
                tables.default_parse_va,
                path.display()
            );
            if live {
                extract_live(&tables, &out, allow_mismatch)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Index { masters, out } => {
            for m in &masters {
                let (records, bytes) = index::write_index(m, &out)?;
                println!(
                    "{}: {records} records, {} KB -> {}",
                    m.display(),
                    bytes / 1024,
                    out.display()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Verify {
            plugin,
            data,
            tables,
            load,
            no_packs,
            show,
            only,
            embedded,
        } => {
            let extra = extra_files(&plugin, &data, load, no_packs);
            verify(
                &plugin,
                &data,
                &extra,
                tables,
                show,
                only.as_deref(),
                embedded,
            )
        }
        Command::Compile {
            plugin,
            scripts,
            data,
            tables,
            load,
            no_packs,
            out,
            dry_run,
            fresh,
            embedded,
        } => compile(
            &plugin,
            scripts.as_deref(),
            &Files {
                data: &data,
                extra: &extra_files(&plugin, &data, load, no_packs),
            },
            tables,
            out.as_deref(),
            Mode {
                dry_run,
                fresh,
                embedded,
            },
        )
        .map(|()| ExitCode::SUCCESS),
    }
}

/// The pre-order packs add records to FalloutNV.esm's FormID space without being masters;
/// mods use them, and the GECK has them loaded.
const PACKS: [&str; 4] = [
    "ClassicPack.esm",
    "MercenaryPack.esm",
    "TribalPack.esm",
    "CaravanPack.esm",
];

/// Files to load alongside the masters: `load`, then the packs found next to the plugin or in
/// `data` (unless `no_packs`).
fn extra_files(
    plugin: &std::path::Path,
    data: &[PathBuf],
    mut load: Vec<String>,
    no_packs: bool,
) -> Vec<String> {
    if !no_packs {
        let found = |name: &str| {
            plugin
                .parent()
                .into_iter()
                .chain(data.iter().map(|d| d.as_path()))
                .any(|d| geckcmp_esp::loadorder::file_in(d, name).is_some())
        };
        load.extend(PACKS.iter().filter(|p| found(p)).map(|p| p.to_string()));
    }
    load
}

#[cfg(windows)]
fn extract_live(
    vanilla: &geckcmp_tables::Tables,
    out: &std::path::Path,
    allow_mismatch: bool,
) -> Result<()> {
    let script = geckcmp_tables::live::extract_running("GECK.exe")?;
    let blocks = geckcmp_tables::live::extract_running_blocks(
        "GECK.exe",
        vanilla.blocks_va,
        vanilla.blocks.len(),
    )?;
    // the live vanilla entries must agree with Geck.exe on disk, except where a plugin is known
    // to rename one: JIP LN turns the unused ClearTrackedCells into GetNVSEVersionFull
    const RENAMED: &[(u32, &str, &str)] = &[(0x127D, "ClearTrackedCells", "GetNVSEVersionFull")];
    let mismatches = vanilla
        .script
        .iter()
        .zip(&script)
        .filter(|(a, b)| {
            let renamed = RENAMED
                .iter()
                .any(|&(op, from, to)| a.opcode == op && a.name == from && b.name == to);
            (a.name != b.name && !renamed) || a.params != b.params
        })
        .count();
    if mismatches > 0 && !allow_mismatch {
        anyhow::bail!(
            "the running GECK disagrees with Geck.exe on disk about {mismatches} vanilla \
             command(s): is it another version, or is the table being read wrong? Nothing \
             written (--allow-mismatch writes all.json anyway)"
        );
    }
    let named = script.iter().filter(|c| !c.name.is_empty()).count();
    let mut tables = geckcmp_tables::Tables {
        source: "running GECK.exe".into(),
        default_parse_va: vanilla.default_parse_va,
        console: vanilla.console.clone(),
        script,
        blocks,
        blocks_va: vanilla.blocks_va,
        enums: vanilla.enums.clone(),
    };
    tables.classify_parsers();
    let path = out.join("all.json");
    tables.save(&path)?;
    println!(
        "live: {} block types ({}), {} entries ({named} named, opcodes {:#06X}..={:#06X}); vanilla mismatches vs Geck.exe: {mismatches} -> {}",
        tables.blocks.len(),
        tables
            .blocks
            .iter()
            .filter(|b| !vanilla.blocks.iter().any(|v| v.name == b.name))
            .map(|b| format!("{:#04X} {}", b.opcode, b.name))
            .collect::<Vec<_>>()
            .join(", "),
        tables.script.len(),
        tables.script.first().map_or(0, |c| c.opcode),
        tables.script.last().map_or(0, |c| c.opcode),
        path.display()
    );
    Ok(())
}

#[cfg(not(windows))]
fn extract_live(_: &geckcmp_tables::Tables, _: &std::path::Path, _: bool) -> Result<()> {
    anyhow::bail!("--live needs Windows")
}

fn load_tables(path: Option<PathBuf>) -> Result<geckcmp_tables::Tables> {
    let path = path.unwrap_or_else(|| {
        let all = PathBuf::from("local/tables/all.json");
        if all.is_file() {
            all
        } else {
            PathBuf::from("local/tables/vanilla.json")
        }
    });
    let mut tables = geckcmp_tables::Tables::load(&path)?;
    // tables from an older `extract --live` lack the enums; take them from the vanilla tables
    // beside it (resolved next to the given file, not the working directory)
    if tables.enums.is_empty() {
        let vanilla = path.with_file_name("vanilla.json");
        if vanilla.is_file() && vanilla != path {
            tables.enums = geckcmp_tables::Tables::load(&vanilla)?.enums;
        }
    }
    if tables.enums.is_empty() {
        anyhow::bail!(
            "{} has no enum tables (actor values etc.); rerun `geckcmp extract`",
            path.display()
        );
    }
    Ok(tables)
}

fn verify(
    plugin: &std::path::Path,
    data: &[PathBuf],
    extra: &[String],
    tables: Option<PathBuf>,
    show: usize,
    only: Option<&str>,
    embedded: bool,
) -> Result<ExitCode> {
    use geckcmp_compiler::verify::{verify_embedded, verify_record, Outcome};
    use std::collections::BTreeMap;
    let tables = load_tables(tables)?;
    let lo = geckcmp_esp::loadorder::LoadOrder::load_with(plugin, data, extra)?;
    let env = geckcmp_compiler::env::Project::new(&tables, &lo);
    let target = lo.target_index();
    let to_target = |raw: u32| lo.to_target_or_placeholder(target, raw);
    let mut total = 0;
    let mut matched = 0;
    let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut mismatches: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut scripts = Vec::new();
    lo.target().for_each_record(&mut |r| {
        if (&r.sig == b"SCPT") != embedded {
            scripts.push(r);
        }
    });
    let reports = scripts.into_iter().flat_map(|rec| {
        if embedded {
            verify_embedded(rec, &env, &to_target)
        } else {
            verify_record(rec, &env, &to_target).into_iter().collect()
        }
    });
    for rep in reports {
        if only.is_some_and(|o| !rep.editor_id.to_lowercase().contains(&o.to_lowercase())) {
            continue;
        }
        total += 1;
        match rep.outcome {
            Outcome::Match => matched += 1,
            Outcome::CompileError(e) => {
                // group by the message without its line number and names
                let key = e
                    .split_once(": ")
                    .map_or(e.as_str(), |(_, m)| m)
                    .split_whitespace()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ");
                errors.entry(sanitize(&key)).or_default().push(format!(
                    "{} {:08X}: {}",
                    sanitize(&rep.editor_id),
                    rep.form_id,
                    sanitize(&e)
                ));
            }
            Outcome::Mismatch { what, detail } => {
                mismatches.entry(sanitize(&what)).or_default().push(format!(
                    "{} {:08X}: {}",
                    sanitize(&rep.editor_id),
                    rep.form_id,
                    sanitize(&detail)
                ))
            }
        }
    }
    let mut groups: Vec<(&String, &Vec<String>, &str)> = errors
        .iter()
        .map(|(k, v)| (k, v, "compile error"))
        .chain(mismatches.iter().map(|(k, v)| (k, v, "mismatch")))
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.1.len()));
    for (k, v, kind) in groups {
        println!("== {kind}: {k} ({})", v.len());
        for line in v.iter().take(show) {
            println!("   {line}");
        }
    }
    println!(
        "{matched}/{total} scripts identical ({:.1}%)",
        // round down, so a single mismatch never shows as 100.0%
        (1000.0 * matched as f64 / total.max(1) as f64).floor() / 10.0
    );
    Ok(verify_exit(matched, total))
}

/// `verify`'s exit status: 0 only when it checked at least one script and all matched.
fn verify_exit(matched: usize, total: usize) -> ExitCode {
    if total == 0 {
        eprintln!("error: no scripts found to verify (wrong plugin, or --only matched nothing?)");
        ExitCode::from(EXIT_NO_SCRIPTS)
    } else if matched != total {
        eprintln!(
            "error: {} of {total} scripts failed to compile or differ from the stored bytecode",
            total - matched
        );
        ExitCode::from(EXIT_MISMATCH)
    } else {
        ExitCode::SUCCESS
    }
}

/// `<EditorID>.gek` files in `dir`, by lowercase EditorID.
fn sources(dir: &std::path::Path) -> Result<std::collections::HashMap<String, String>> {
    let mut map = std::collections::HashMap::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gek"))
        {
            let bytes = std::fs::read(&path)?;
            let text =
                decode_source(&bytes).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            let stem = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            map.insert(stem, text.replace("\r\n", "\n").replace('\n', "\r\n"));
        }
    }
    Ok(map)
}

/// A source file's text as the GECK stores it: 8-bit Windows-1252, one byte per character.
/// A UTF-8 file (an editor's default) is converted, and a byte-order mark dropped; a file that
/// isn't UTF-8 is taken as Windows-1252 already.
fn decode_source(bytes: &[u8]) -> Result<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let Ok(utf8) = std::str::from_utf8(bytes) else {
        return Ok(bytes.iter().map(|&b| b as char).collect());
    };
    utf8.chars()
        .map(|c| {
            to_1252(c)
                .map(char::from)
                .ok_or_else(|| anyhow::anyhow!("`{c}` can't be written in a script (Windows-1252)"))
        })
        .collect()
}

/// The Windows-1252 byte for a character, if it has one.
fn to_1252(c: char) -> Option<u8> {
    // 0x80-0x9F are typographic characters in Windows-1252, not control codes
    const HIGH: [(char, u8); 27] = [
        ('\u{20AC}', 0x80),
        ('\u{201A}', 0x82),
        ('\u{0192}', 0x83),
        ('\u{201E}', 0x84),
        ('\u{2026}', 0x85),
        ('\u{2020}', 0x86),
        ('\u{2021}', 0x87),
        ('\u{02C6}', 0x88),
        ('\u{2030}', 0x89),
        ('\u{0160}', 0x8A),
        ('\u{2039}', 0x8B),
        ('\u{0152}', 0x8C),
        ('\u{017D}', 0x8E),
        ('\u{2018}', 0x91),
        ('\u{2019}', 0x92),
        ('\u{201C}', 0x93),
        ('\u{201D}', 0x94),
        ('\u{2022}', 0x95),
        ('\u{2013}', 0x96),
        ('\u{2014}', 0x97),
        ('\u{02DC}', 0x98),
        ('\u{2122}', 0x99),
        ('\u{0161}', 0x9A),
        ('\u{203A}', 0x9B),
        ('\u{0153}', 0x9C),
        ('\u{017E}', 0x9E),
        ('\u{0178}', 0x9F),
    ];
    match c as u32 {
        0..=0x7F | 0xA0..=0xFF => Some(c as u32 as u8),
        _ => HIGH.iter().find(|(h, _)| *h == c).map(|(_, b)| *b),
    }
}

/// Embedded-script sources, by lowercase record name (EditorID, or FormID in hex) and script
/// index: the `<Record>.<n>.gek` entries of `sources`, which are taken out of it.
type EmbeddedSources = HashMap<String, HashMap<usize, String>>;

fn take_embedded(sources: &mut HashMap<String, String>) -> Result<EmbeddedSources> {
    let mut keys: Vec<String> = sources.keys().cloned().collect();
    keys.sort();
    let mut out = EmbeddedSources::new();
    for key in keys {
        let Some((record, digits)) = key.rsplit_once('.') else {
            continue;
        };
        if record.is_empty() || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // one spelling per script: `.00` and `.0` would both be script 0
        let Some(n) = digits
            .parse::<usize>()
            .ok()
            .filter(|n| n.to_string() == digits)
        else {
            anyhow::bail!("{key}.gek: write the script number without leading zeros");
        };
        // a FormID may be written without its leading zeros
        let record = if record.len() <= 8 && record.bytes().all(|b| b.is_ascii_hexdigit()) {
            format!("{:08x}", u32::from_str_radix(record, 16).unwrap())
        } else {
            record.to_string()
        };
        // a result box holds just its lines; a file usually ends with a line break
        let text = sources.remove(&key).unwrap();
        let text = text.trim_end().to_string();
        if out
            .entry(record.clone())
            .or_default()
            .insert(n, text)
            .is_some()
        {
            anyhow::bail!("{key}.gek: another file is the source of {record}'s script {n} too");
        }
    }
    Ok(out)
}

/// A script source must start with `scn <its file name>`: the file name is the record's
/// EditorID, and the GECK takes a script's EditorID from that line.
fn check_scn_lines(sources: &HashMap<String, String>) -> Result<()> {
    let mut bad = Vec::new();
    for (stem, text) in sources {
        let first = text
            .lines()
            .map(|l| l.split(';').next().unwrap_or_default().trim())
            .find(|l| !l.is_empty());
        let mut words = first.unwrap_or_default().split_whitespace();
        let kw = words.next().unwrap_or_default();
        let named = words.next().unwrap_or_default();
        let is_scn = kw.eq_ignore_ascii_case("scn") || kw.eq_ignore_ascii_case("scriptname");
        if !is_scn {
            bad.push(format!("{stem}.gek: the first line must be `scn {stem}`"));
        } else if !named.eq_ignore_ascii_case(stem) {
            bad.push(format!(
                "{stem}.gek: `scn {named}` doesn't match the file name (the file name is the EditorID)"
            ));
        }
    }
    if !bad.is_empty() {
        bad.sort();
        anyhow::bail!("{}", bad.join("; "));
    }
    Ok(())
}

/// The record names an embedded source can use: its EditorID, and its FormID in hex.
fn record_names(rec: &geckcmp_esp::Record) -> Result<Vec<String>> {
    let mut names = vec![format!("{:08x}", rec.form_id)];
    if let Some(e) = rec.editor_id()? {
        let e = e.to_lowercase();
        if e != names[0] {
            names.insert(0, e);
        }
    }
    Ok(names)
}

/// Match every embedded source to a record of the plugin and one of its embedded scripts, or
/// fail: a record can't be given new scripts, only new text for the ones it has.
fn check_embedded(plugin: &geckcmp_esp::Plugin, files: &EmbeddedSources) -> Result<()> {
    let mut found: HashMap<&str, usize> = HashMap::new();
    let mut matches: HashMap<&str, Vec<u32>> = HashMap::new();
    let mut problems = Vec::new();
    plugin.for_each_record(&mut |rec| {
        if &rec.sig == b"SCPT" {
            return;
        }
        let Ok(names) = record_names(rec) else { return };
        let given: Vec<&String> = names.iter().filter(|n| files.contains_key(*n)).collect();
        if given.len() > 1 {
            problems.push(format!(
                "{} and {} name the same record",
                given[0], given[1]
            ));
        }
        for name in given {
            let count = rec
                .subrecords()
                .map(|s| geckcmp_compiler::embedded::blocks(&s).len())
                .unwrap_or(0);
            let (key, sources) = files.get_key_value(name.as_str()).unwrap();
            found.insert(key, count);
            matches.entry(key).or_default().push(rec.form_id);
            for n in sources.keys().filter(|&&n| n >= count) {
                problems.push(format!(
                    "{key}.{n}.gek: the record has {count} embedded script(s), numbered from 0"
                ));
            }
        }
    });
    // one name, one record: an EditorID two records share (or one equal to another record's
    // FormID) would rewrite both
    for (key, ids) in &matches {
        if ids.len() > 1 {
            let ids: Vec<String> = ids.iter().map(|i| format!("{i:08X}")).collect();
            problems.push(format!(
                "{key}.<n>.gek: names {} records ({}); use the FormID",
                ids.len(),
                ids.join(", ")
            ));
        }
    }
    for key in files.keys().filter(|k| !found.contains_key(k.as_str())) {
        problems.push(format!(
            "{key}.<n>.gek: no record of that EditorID or FormID in the plugin holds embedded \
             scripts (the FormID as stored in the plugin: its own records start with its master \
             count, not a load-order index)"
        ));
    }
    if !problems.is_empty() {
        problems.sort();
        anyhow::bail!("embedded sources: {}", problems.join("; "));
    }
    Ok(())
}

/// Where a plugin's masters are found, and the extra files loaded alongside them.
struct Files<'a> {
    data: &'a [PathBuf],
    extra: &'a [String],
}

/// How `compile` runs: write nothing, renumber from scratch, include embedded scripts.
#[derive(Default)]
struct Mode {
    dry_run: bool,
    fresh: bool,
    embedded: bool,
}

fn compile(
    plugin: &std::path::Path,
    scripts: Option<&std::path::Path>,
    files: &Files,
    tables: Option<PathBuf>,
    out: Option<&std::path::Path>,
    mode: Mode,
) -> Result<()> {
    use geckcmp_compiler::write::{compile_embedded_into, compile_into, Change};
    let Mode {
        dry_run,
        fresh,
        embedded,
    } = mode;
    let Files { data, extra } = *files;
    let tables = load_tables(tables)?;
    let mut sources = match scripts {
        Some(d) => sources(d)?,
        None => Default::default(),
    };
    let embedded_files = take_embedded(&mut sources)?;
    check_scn_lines(&sources)?;
    let name = plugin
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut current = geckcmp_esp::Plugin::load(plugin)?;
    check_embedded(&current, &embedded_files)?;
    let find = |m: &str| {
        plugin
            .parent()
            .into_iter()
            .chain(data.iter().map(|d| d.as_path()))
            .find_map(|d| geckcmp_esp::loadorder::file_in(d, m))
            .ok_or_else(|| anyhow::anyhow!("{m} not found"))
    };
    // extra files don't change between passes; the ones listed as masters load as masters
    let masters_now = current.masters()?;
    let mut extras = Vec::new();
    for e in extra {
        if !masters_now.iter().any(|m| m.eq_ignore_ascii_case(e)) && !e.eq_ignore_ascii_case(&name)
        {
            extras.push((e.clone(), geckcmp_esp::Plugin::load(find(e)?)?));
        }
    }
    if let Some(d) = scripts {
        for (id, fid) in newscripts::create_missing(&mut current, &name, d, &find, &extras)? {
            println!("created {} {fid:08X}", sanitize(&id));
        }
    }
    let mut rewritten = std::collections::BTreeSet::new();
    // warnings and info for scripts compiled from source files, shown once (each pass repeats
    // them)
    let mut warnings = std::collections::BTreeSet::new();
    let mut info = std::collections::BTreeSet::new();
    // a script can read another script's variables, so compile until nothing changes. A script
    // that reads variables of a script not compiled yet fails in an early pass and succeeds in a
    // later one, so errors stop the build only once a pass makes no progress.
    let mut pass = 0;
    loop {
        pass += 1;
        let mut masters = Vec::new();
        for m in current.masters()? {
            let path = find(&m).map_err(|_| anyhow::anyhow!("master {m} not found"))?;
            masters.push((m, geckcmp_esp::Plugin::load(path)?));
        }
        masters.push((name.clone(), current.clone()));
        let lo = geckcmp_esp::loadorder::LoadOrder::from_parts(masters, extras.clone())?;
        let env = geckcmp_compiler::env::Project::new(&tables, &lo);
        let mut next = current.clone();
        let mut changed = 0;
        let mut errors = Vec::new();
        next.for_each_record_mut(&mut |rec| {
            if &rec.sig != b"SCPT" {
                let names = record_names(rec)?;
                let files = names
                    .iter()
                    .find_map(|n| embedded_files.get(n))
                    .cloned()
                    .unwrap_or_default();
                let stored = embedded && rec.subrecords()?.iter().any(|s| &s.sig == b"SCTX");
                if stored || !files.is_empty() {
                    let edid = rec
                        .editor_id()?
                        .unwrap_or_else(|| format!("{:08X}", rec.form_id));
                    match compile_embedded_into(rec, &env, fresh && pass == 1, &files, embedded) {
                        Ok((n, notes)) => {
                            for (line, m) in notes.warnings {
                                warnings.insert(format!("{edid}: line {line}: {m}"));
                            }
                            for (line, m) in notes.info {
                                info.insert(format!("{edid}: line {line}: {m}"));
                            }
                            if n > 0 {
                                changed += 1;
                                rewritten.insert(edid);
                            }
                        }
                        Err(e) => errors.push(format!("{}: {e}", sanitize(&edid))),
                    }
                }
                return Ok(());
            }
            let edid = rec.editor_id()?.unwrap_or_default();
            let from_file = sources.get(&edid.to_lowercase());
            let source = match from_file {
                Some(s) => s.clone(),
                None => match rec.subrecords()?.into_iter().find(|s| &s.sig == b"SCTX") {
                    Some(s) => s.data.iter().map(|&b| b as char).collect(),
                    None => return Ok(()),
                },
            };
            match compile_into(rec, source.trim_end_matches('\0'), &env, fresh && pass == 1) {
                Ok((change, notes)) => {
                    // stored text compiled as the GECK compiled it; only new source warns
                    if from_file.is_some() {
                        for (line, m) in notes.warnings {
                            warnings.insert(format!("{edid}: line {line}: {m}"));
                        }
                        for (line, m) in notes.info {
                            info.insert(format!("{edid}: line {line}: {m}"));
                        }
                    }
                    if let Change::Rewritten = change {
                        changed += 1;
                        rewritten.insert(edid);
                    }
                }
                Err(e) => errors.push(format!("{}: {e}", sanitize(&edid))),
            }
            Ok(())
        })?;
        if !errors.is_empty() && (changed == 0 || pass >= 20) {
            for w in &warnings {
                eprintln!("warning: {}", sanitize(w));
            }
            for e in &errors {
                eprintln!("error: {}", sanitize(e));
            }
            anyhow::bail!(
                "{} script(s) failed to compile; nothing written",
                errors.len()
            );
        }
        current = next;
        if changed == 0 {
            println!("pass {pass}: no changes");
            break;
        }
        if errors.is_empty() {
            println!("pass {pass}: {changed} script(s) rewritten");
        } else {
            println!(
                "pass {pass}: {changed} script(s) rewritten, {} retried next pass",
                errors.len()
            );
        }
        if pass >= 20 {
            break;
        }
    }
    for w in &warnings {
        eprintln!("warning: {}", sanitize(w));
    }
    for i in &info {
        eprintln!("info: {}", sanitize(i));
    }
    println!(
        "{} script(s) compiled into {name}: {}",
        rewritten.len(),
        sanitize(&rewritten.iter().cloned().collect::<Vec<_>>().join(", "))
    );
    if dry_run {
        println!("dry run: nothing written");
        return Ok(());
    }
    if !rewritten.is_empty() || out.is_some() {
        let target = out.unwrap_or(plugin);
        current.save(target)?;
        println!("wrote {}", sanitize(&target.display().to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use geckcmp_esp::{Group, Item, Plugin, Subrecord};
    use std::path::Path;

    #[test]
    fn plugin_text_cannot_start_a_workflow_command() {
        let evil = "Evil\n::error::pwned\r::set-output name=x::y\u{1b}[0m\u{85}";
        let clean = sanitize(evil);
        assert_eq!(
            clean,
            "Evil\\x0A::error::pwned\\x0D::set-output name=x::y\\x1B[0m\\x85"
        );
        assert!(!clean.contains(['\n', '\r']));
        // ordinary text, spaces and non-ASCII letters pass through
        assert_eq!(sanitize("Caf\u{e9} Name_01"), "Caf\u{e9} Name_01");
    }

    #[test]
    fn verify_exit_codes() {
        assert_eq!(verify_exit(3, 3), ExitCode::SUCCESS);
        assert_eq!(verify_exit(2, 3), ExitCode::from(EXIT_MISMATCH));
        assert_eq!(verify_exit(0, 3), ExitCode::from(EXIT_MISMATCH));
        assert_eq!(verify_exit(0, 0), ExitCode::from(EXIT_NO_SCRIPTS));
    }

    #[test]
    fn new_local_folder_is_gitignored() {
        let root = std::env::temp_dir().join(format!("geckcmp-local-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        create_output_dir(&root.join("local/tables")).unwrap();
        let ignore = root.join("local/.gitignore");
        assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "*\n");
        // an existing .gitignore is kept, and other folders get none
        std::fs::write(&ignore, "mine\n").unwrap();
        create_output_dir(&root.join("local/index")).unwrap();
        assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "mine\n");
        create_output_dir(&root.join("other")).unwrap();
        assert!(!root.join("other/.gitignore").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn zstr(s: &str) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    }

    /// A script reading a quest variable that only the same compile adds: the reader fails in
    /// the first pass and compiles in the next, once the quest script has its new variable.
    #[test]
    fn reads_a_variable_added_in_the_same_compile() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/action-test");
        let mut plugin = Plugin::load(here.join("ActionTest.esp")).unwrap();
        let mut script = None;
        plugin.for_each_record(&mut |r| script = Some(r.clone()));
        let script = script.unwrap();
        let sid = script.form_id;

        let mut quest = script.clone();
        quest.sig = *b"QUST";
        quest.form_id = sid + 1;
        quest
            .set_subrecords(&[
                Subrecord::new(b"EDID", zstr("ActionTestQuest")),
                Subrecord::new(b"SCRI", sid.to_le_bytes().to_vec()),
            ])
            .unwrap();
        let mut reader = script.clone();
        reader.form_id = sid + 2;
        reader
            .set_subrecords(&[Subrecord::new(b"EDID", zstr("ReaderScript"))])
            .unwrap();
        for item in plugin.groups.iter_mut() {
            if let Item::Group(g) = item {
                g.items.push(Item::Record(reader.clone()));
            }
        }
        plugin.groups.push(Item::Group(Group {
            label: *b"QUST",
            group_type: 0,
            tail: [0; 8],
            items: vec![Item::Record(quest)],
        }));

        let dir = std::env::temp_dir().join(format!("geckcmp-passes-{}", std::process::id()));
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        plugin.save(dir.join("Test.esp")).unwrap();
        std::fs::write(
            src.join("ActionTestScript.gek"),
            "scn ActionTestScript\r\n\r\nshort iCount\r\nfloat fTotal\r\nshort iNew\r\n\r\nbegin GameMode\r\n\tset iNew to 1\r\nend\r\n",
        )
        .unwrap();
        std::fs::write(
            src.join("ReaderScript.gek"),
            "scn ReaderScript\r\n\r\nbegin GameMode\r\n\tset ActionTestQuest.iNew to 2\r\nend\r\n",
        )
        .unwrap();

        let files = Files {
            data: &[],
            extra: &[],
        };
        let result = compile(
            &dir.join("Test.esp"),
            Some(&src),
            &files,
            Some(here.join("tables.json")),
            Some(&dir.join("Out.esp")),
            Mode::default(),
        );
        let out = Plugin::load(dir.join("Out.esp"));
        std::fs::remove_dir_all(&dir).unwrap();
        result.unwrap();
        let mut compiled = false;
        out.unwrap().for_each_record(&mut |r| {
            if r.editor_id().unwrap().as_deref() == Some("ReaderScript") {
                compiled = r.subrecords().unwrap().iter().any(|s| &s.sig == b"SCDA");
            }
        });
        assert!(compiled, "ReaderScript was not compiled");
    }

    /// `<Record>.<n>.gek` replaces embedded script n of that record, named by EditorID or by
    /// FormID; a file for a record or script that doesn't exist stops the compile.
    #[test]
    fn embedded_sources_from_files() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/action-test");
        let mut plugin = Plugin::load(here.join("ActionTest.esp")).unwrap();
        let mut script = None;
        plugin.for_each_record(&mut |r| script = Some(r.clone()));
        let script = script.unwrap();
        // a terminal with two menu items, each with an (empty) embedded script
        let mut term = script.clone();
        term.sig = *b"TERM";
        term.form_id = script.form_id + 1;
        let schr = Subrecord::new(b"SCHR", vec![0; 20]);
        term.set_subrecords(&[
            Subrecord::new(b"EDID", zstr("TestTerminal")),
            Subrecord::new(b"ITXT", zstr("one")),
            schr.clone(),
            Subrecord::new(b"ITXT", zstr("two")),
            schr,
        ])
        .unwrap();
        let term_id = term.form_id;
        // a quest running ActionTestScript, whose variable the menu item sets
        let mut quest = script.clone();
        quest.sig = *b"QUST";
        quest.form_id = script.form_id + 2;
        quest
            .set_subrecords(&[
                Subrecord::new(b"EDID", zstr("ActionTestQuest")),
                Subrecord::new(b"SCRI", script.form_id.to_le_bytes().to_vec()),
            ])
            .unwrap();
        for (label, rec) in [(*b"QUST", quest), (*b"TERM", term)] {
            plugin.groups.push(Item::Group(Group {
                label,
                group_type: 0,
                tail: [0; 8],
                items: vec![Item::Record(rec)],
            }));
        }

        let dir = std::env::temp_dir().join(format!("geckcmp-embsrc-{}", std::process::id()));
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        plugin.save(dir.join("Test.esp")).unwrap();
        std::fs::write(src.join("TestTerminal.0.gek"), "; nothing here\r\n").unwrap();
        std::fs::write(
            src.join("TestTerminal.1.gek"),
            "set ActionTestQuest.iCount to 3\r\n",
        )
        .unwrap();
        let run = |out: &str| {
            compile(
                &dir.join("Test.esp"),
                Some(&src),
                &Files {
                    data: &[],
                    extra: &[],
                },
                Some(here.join("tables.json")),
                Some(&dir.join(out)),
                Mode::default(),
            )
        };
        let first = run("Out.esp");
        let out = Plugin::load(dir.join("Out.esp"));
        // by FormID, for a script that isn't there
        std::fs::remove_file(src.join("TestTerminal.0.gek")).unwrap();
        std::fs::remove_file(src.join("TestTerminal.1.gek")).unwrap();
        std::fs::write(src.join(format!("{term_id:08X}.2.gek")), "x").unwrap();
        let missing = run("Out2.esp");
        std::fs::remove_dir_all(&dir).unwrap();
        first.unwrap();
        let mut texts = Vec::new();
        let mut scda = 0;
        out.unwrap().for_each_record(&mut |r| {
            if &r.sig == b"TERM" {
                for s in r.subrecords().unwrap() {
                    match &s.sig {
                        b"SCTX" => texts.push(String::from_utf8_lossy(&s.data).into_owned()),
                        b"SCDA" => scda += 1,
                        _ => {}
                    }
                }
            }
        });
        assert_eq!(
            texts,
            vec!["; nothing here", "set ActionTestQuest.iCount to 3"]
        );
        // the comment-only script has no bytecode, as the GECK writes it
        assert_eq!(scda, 1);
        let err = missing.unwrap_err().to_string();
        assert!(err.contains("2 embedded script(s)"), "{err}");
    }

    #[test]
    fn source_text_is_windows_1252() {
        // a UTF-8 file with a byte-order mark and typographic quotes
        let text = decode_source("\u{FEFF}say \u{201C}caf\u{E9}\u{201D}".as_bytes()).unwrap();
        let bytes: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
        assert_eq!(bytes, b"say \x93caf\xE9\x94");
        // not UTF-8: already 8-bit, kept byte for byte
        assert_eq!(decode_source(b"caf\xE9").unwrap(), "caf\u{E9}");
        assert!(decode_source("\u{4E2D}".as_bytes()).is_err());
    }

    #[test]
    fn embedded_file_names() {
        let mut sources: HashMap<String, String> = [
            ("aaterminal.0", "a\r\n  \r\n"),
            ("b86a4.1", "b"),
            ("realscript", "scn RealScript"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let files = take_embedded(&mut sources).unwrap();
        assert_eq!(files["aaterminal"][&0], "a");
        // a FormID without its leading zeros
        assert_eq!(files["000b86a4"][&1], "b");
        assert_eq!(sources.len(), 1, "script sources stay");

        let dup = |names: &[&str]| {
            let mut m: HashMap<String, String> = names
                .iter()
                .map(|n| (n.to_string(), String::new()))
                .collect();
            take_embedded(&mut m).unwrap_err().to_string()
        };
        assert!(dup(&["x.00"]).contains("leading zeros"));
        assert!(dup(&["b86a4.0", "000b86a4.0"]).contains("too"));
    }
}
