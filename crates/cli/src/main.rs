use anyhow::Result;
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
    Compile,
    /// Compile every script in a plugin and compare with its GECK-compiled bytecode.
    Verify,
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
        Command::Compile | Command::Verify => anyhow::bail!("not implemented yet"),
    }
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
