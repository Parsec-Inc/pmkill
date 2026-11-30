mod constants;
mod groups;
mod killer;
mod procs;
mod tui;
mod utils;

use anyhow::Result;
use clap::{Parser, Subcommand};

use constants::APP_WIDTH;
use groups::{SortBy, View};
use utils::human_kb;

/// Mostra quem está usando RAM e swap, agrupado por aplicação, e encerra vários de uma vez.
#[derive(Parser)]
#[command(name = "pmkill", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Ordem inicial da lista.
    #[arg(long, value_enum, default_value_t = SortBy::Total, global = true)]
    by: SortBy,
}

#[derive(Subcommand)]
enum Command {
    /// Imprime a lista no terminal, sem abrir a interface.
    List {
        /// Um processo por linha em vez de uma aplicação por linha.
        #[arg(long)]
        processes: bool,
        /// Mostra só o que contém este texto no nome, aplicação ou comando.
        #[arg(long, default_value = "")]
        filter: String,
        /// Quantas linhas imprimir.
        #[arg(short = 'n', long)]
        limit: Option<usize>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None => tui::run(cli.by),
        Some(Command::List { processes, filter, limit }) => {
            print_list(if processes { View::Processes } else { View::Apps }, cli.by, &filter, limit);
            Ok(())
        }
    }
}

fn print_list(view: View, sort: SortBy, filter: &str, limit: Option<usize>) {
    let snapshot = procs::snapshot();
    let rows = groups::entries(&snapshot, &groups::owners(&snapshot), view, sort, filter);
    println!("{:<APP_WIDTH$} {:>6} {:>9} {:>9} {:>9}  DETALHE", view.label().to_uppercase(), "PROCS", "RAM", "SWAP", "TOTAL");
    for entry in rows.iter().take(limit.unwrap_or(usize::MAX)) {
        let detail = match view {
            View::Apps => entry.summary.clone(),
            View::Processes => format!("{} · {}", entry.app, entry.summary),
        };
        println!(
            "{:<APP_WIDTH$.APP_WIDTH$} {:>6} {:>9} {:>9} {:>9}  {}",
            entry.title,
            entry.pids.len(),
            human_kb(entry.rss_kb),
            human_kb(entry.swap_kb),
            human_kb(entry.total_kb()),
            detail
        );
    }
}
