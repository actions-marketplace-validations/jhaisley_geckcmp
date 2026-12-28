use clap::{Parser, Subcommand};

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
    Extract,
    /// Compile every script in a plugin and write the results into it.
    Compile,
    /// Compile every script in a plugin and compare with its GECK-compiled bytecode.
    Verify,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Extract | Command::Compile | Command::Verify => {
            anyhow::bail!("not implemented yet")
        }
    }
}
