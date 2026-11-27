#![forbid(unsafe_code)]
use clap::{Parser, Subcommand};
#[derive(Parser)]
#[command(name = "gtk4", about = "SigmaOS GTK4 toolkit")]
struct Cli { #[command(subcommand)] cmd: Commands }
#[derive(Subcommand)]
enum Commands { List, Status }
fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::List   => println!("gtk4: no entries configured."),
        Commands::Status => println!("gtk4: ready."),
    }
}
