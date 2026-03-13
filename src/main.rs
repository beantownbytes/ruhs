mod core;
mod output;

use std::io::IsTerminal;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};

const COMMON_EXCLUDES: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    "venv",
    ".venv",
    ".tox",
    ".pytest_cache",
    ".mypy_cache",
    ".DS_Store",
    "*.egg-info",
    "dist",
    "build",
    ".next",
    "target",
    ".cargo",
    ".rustup",
    "*.pyc",
];

#[derive(Parser)]
#[command(name = "ruhs", version, about = "Find largest files and directories")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    #[command(about = "Find largest files")]
    Files {
        #[arg(default_value = ".")]
        directory: PathBuf,

        #[arg(short, long, default_value_t = 10)]
        number: usize,

        #[arg(short, long)]
        all: bool,

        #[arg(short, long)]
        exclude: Vec<String>,

        #[arg(short = 'x', long)]
        exclude_common: bool,

        #[arg(short, long, value_parser = parse_size_arg)]
        min_size: Option<u64>,

        #[arg(short, long)]
        json: bool,

        #[arg(long)]
        no_progress: bool,
    },
    #[command(about = "Find largest directories")]
    Dirs {
        #[arg(default_value = ".")]
        directory: PathBuf,

        #[arg(short, long, default_value_t = 10)]
        number: usize,

        #[arg(short, long)]
        all: bool,

        #[arg(short, long, default_value_t = 1)]
        depth: usize,

        #[arg(short, long)]
        exclude: Vec<String>,

        #[arg(short = 'x', long)]
        exclude_common: bool,

        #[arg(short, long, value_parser = parse_size_arg)]
        min_size: Option<u64>,

        #[arg(short, long)]
        json: bool,

        #[arg(long)]
        no_progress: bool,
    },
}

fn parse_size_arg(s: &str) -> Result<u64, String> {
    core::parse_size(s)
}

fn build_excludes(exclude: &[String], exclude_common: bool) -> Vec<String> {
    let mut patterns = exclude.to_vec();
    if exclude_common {
        patterns.extend(COMMON_EXCLUDES.iter().map(|s| (*s).to_string()));
    }
    patterns
}

fn make_progress_bar(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg} [{elapsed_precise}] {pos} items")
            .unwrap()
            .tick_chars("|/-\\"),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(std::time::Duration::from_millis(100));
    pb
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Files {
            directory,
            number,
            all,
            exclude,
            exclude_common,
            min_size,
            json,
            no_progress,
        } => {
            let excludes = build_excludes(&exclude, exclude_common);
            let limit = if all { None } else { Some(number) };
            let min = min_size.unwrap_or(0);

            let show_progress =
                !no_progress && !json && std::io::stderr().is_terminal();

            let results = if show_progress {
                let pb = make_progress_bar("Scanning files");
                let callback = move |count: u64| {
                    pb.set_position(count);
                };
                let results =
                    core::find_large_files(&directory, limit, &excludes, min, Some(&callback));
                results
            } else {
                core::find_large_files(&directory, limit, &excludes, min, None)
            };

            if json {
                output::print_json(&results);
            } else {
                output::print_table(&results);
            }
        }
        Commands::Dirs {
            directory,
            number,
            all,
            depth,
            exclude,
            exclude_common,
            min_size,
            json,
            no_progress,
        } => {
            let excludes = build_excludes(&exclude, exclude_common);
            let limit = if all { None } else { Some(number) };
            let min = min_size.unwrap_or(0);

            let show_progress =
                !no_progress && !json && std::io::stderr().is_terminal();

            let results = if show_progress {
                let pb = make_progress_bar("Scanning directories");

                #[cfg(feature = "parallel")]
                let callback = move |count: u64| {
                    pb.set_position(count);
                };
                #[cfg(not(feature = "parallel"))]
                let callback = move |count: u64| {
                    pb.set_position(count);
                };

                core::find_large_dirs(&directory, depth, limit, &excludes, min, Some(&callback))
            } else {
                core::find_large_dirs(&directory, depth, limit, &excludes, min, None)
            };

            if json {
                output::print_json(&results);
            } else {
                output::print_table(&results);
            }
        }
    }
}
