use anyhow::Result;

mod index;
use clap::{Parser, Subcommand};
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
    },
    /// Compile every script in a plugin and write the results into it.
    Compile {
        /// The plugin to compile into (rewritten in place unless --out is given).
        plugin: PathBuf,
        /// Folder of `<EditorID>.gek` sources; scripts without one compile from their stored text.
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
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Extract { game, out, live } => {
            let tables = geckcmp_tables::extract_geck(game.join("Geck.exe"))?;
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
                extract_live(&tables, &out)?;
            }
            Ok(())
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
            Ok(())
        }
        Command::Verify {
            plugin,
            data,
            tables,
            load,
            no_packs,
            show,
            only,
        } => {
            let extra = extra_files(&plugin, &data, load, no_packs);
            verify(&plugin, &data, &extra, tables, show, only.as_deref())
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
        } => compile(
            &plugin,
            scripts.as_deref(),
            &Files {
                data: &data,
                extra: &extra_files(&plugin, &data, load, no_packs),
            },
            tables,
            out.as_deref(),
            dry_run,
            fresh,
        ),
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
fn extract_live(vanilla: &geckcmp_tables::Tables, out: &std::path::Path) -> Result<()> {
    let script = geckcmp_tables::live::extract_running("GECK.exe")?;
    let blocks = geckcmp_tables::live::extract_running_blocks(
        "GECK.exe",
        vanilla.blocks_va,
        vanilla.blocks.len(),
    )?;
    // the live vanilla entries must agree with Geck.exe on disk
    let mismatches = vanilla
        .script
        .iter()
        .zip(&script)
        .filter(|(a, b)| a.name != b.name || a.params != b.params)
        .count();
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
fn extract_live(_: &geckcmp_tables::Tables, _: &std::path::Path) -> Result<()> {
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
) -> Result<()> {
    use geckcmp_compiler::verify::{verify_record, Outcome};
    use std::collections::BTreeMap;
    let tables = load_tables(tables)?;
    let lo = geckcmp_esp::loadorder::LoadOrder::load_with(plugin, data, extra)?;
    let env = geckcmp_compiler::env::Project::new(&tables, &lo);
    let target = lo.target_index();
    let to_target = |raw: u32| lo.to_target(target, raw);
    let mut total = 0;
    let mut matched = 0;
    let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut mismatches: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut scripts = Vec::new();
    lo.target().for_each_record(&mut |r| {
        if &r.sig == b"SCPT" {
            scripts.push(r);
        }
    });
    for rec in scripts {
        let Some(rep) = verify_record(rec, &env, &to_target) else {
            continue;
        };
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
                errors
                    .entry(key)
                    .or_default()
                    .push(format!("{} {:08X}: {e}", rep.editor_id, rep.form_id));
            }
            Outcome::Mismatch { what, detail } => mismatches
                .entry(what)
                .or_default()
                .push(format!("{} {:08X}: {detail}", rep.editor_id, rep.form_id)),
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
    Ok(())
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
            // scripts are 8-bit text; keep every byte as one character
            let text: String = bytes.iter().map(|&b| b as char).collect();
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

/// Where a plugin's masters are found, and the extra files loaded alongside them.
struct Files<'a> {
    data: &'a [PathBuf],
    extra: &'a [String],
}

fn compile(
    plugin: &std::path::Path,
    scripts: Option<&std::path::Path>,
    files: &Files,
    tables: Option<PathBuf>,
    out: Option<&std::path::Path>,
    dry_run: bool,
    fresh: bool,
) -> Result<()> {
    use geckcmp_compiler::write::{compile_into, Change};
    let Files { data, extra } = *files;
    let tables = load_tables(tables)?;
    let sources = match scripts {
        Some(d) => sources(d)?,
        None => Default::default(),
    };
    let name = plugin
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut current = geckcmp_esp::Plugin::load(plugin)?;
    let find = |m: &str| {
        data.iter()
            .map(|d| d.as_path())
            .chain(plugin.parent())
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
    let mut rewritten = std::collections::BTreeSet::new();
    // a script can read another script's variables, so compile until nothing changes
    for pass in 1..=4 {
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
                return Ok(());
            }
            let edid = rec.editor_id()?.unwrap_or_default();
            let source = match sources.get(&edid.to_lowercase()) {
                Some(s) => s.clone(),
                None => match rec.subrecords()?.into_iter().find(|s| &s.sig == b"SCTX") {
                    Some(s) => s.data.iter().map(|&b| b as char).collect(),
                    None => return Ok(()),
                },
            };
            match compile_into(rec, source.trim_end_matches('\0'), &env, fresh && pass == 1) {
                Ok(Change::Rewritten) => {
                    changed += 1;
                    rewritten.insert(edid);
                }
                Ok(Change::Unchanged) => {}
                Err(e) => errors.push(format!("{edid}: {e}")),
            }
            Ok(())
        })?;
        if !errors.is_empty() {
            for e in &errors {
                eprintln!("error: {e}");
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
        println!("pass {pass}: {changed} script(s) rewritten");
    }
    println!(
        "{} script(s) compiled into {name}: {}",
        rewritten.len(),
        rewritten.iter().cloned().collect::<Vec<_>>().join(", ")
    );
    if dry_run {
        println!("dry run: nothing written");
        return Ok(());
    }
    if !rewritten.is_empty() || out.is_some() {
        let target = out.unwrap_or(plugin);
        current.save(target)?;
        println!("wrote {}", target.display());
    }
    Ok(())
}
