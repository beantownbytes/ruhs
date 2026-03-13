use colored::Colorize;
use serde::Serialize;

use crate::core::{SizeEntry, format_size};

#[derive(Serialize)]
struct JsonEntry {
    path: String,
    size_human: String,
    size_bytes: u64,
}

pub fn print_json(entries: &[SizeEntry]) {
    let json_entries: Vec<JsonEntry> = entries
        .iter()
        .map(|e| JsonEntry {
            path: e.path.display().to_string(),
            size_human: format_size(e.size),
            size_bytes: e.size,
        })
        .collect();

    println!("{}", serde_json::to_string_pretty(&json_entries).unwrap());
}

fn colorize_size(size: u64, text: &str) -> String {
    if size >= 1024u64.pow(3) {
        text.red().bold().to_string()
    } else if size >= 1024u64.pow(2) {
        text.yellow().to_string()
    } else if size >= 1024 {
        text.cyan().to_string()
    } else {
        text.green().to_string()
    }
}

pub fn print_table(entries: &[SizeEntry]) {
    if entries.is_empty() {
        println!("No results found.");
        return;
    }

    let size_width = entries
        .iter()
        .map(|e| format_size(e.size).len())
        .max()
        .unwrap_or(4)
        .max(4);

    println!(
        "{:<width$}    {}",
        "Size".bold(),
        "Path".bold(),
        width = size_width
    );
    println!("{}", "\u{2500}".repeat(size_width + 4 + 40));

    for entry in entries {
        let size_str = format_size(entry.size);
        let colored = colorize_size(entry.size, &size_str);
        println!(
            "{:<width$}    {}",
            colored,
            entry.path.display(),
            width = size_width
        );
    }
}
