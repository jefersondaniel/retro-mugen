//! `retro-mugen-packer`: turns a M.U.G.E.N game, a folder or a `.zip`, `.7z` or `.rar` archive,
//! into a new folder retro-mugen can play. Every file reference the game makes is made
//! to name its file exactly, as retro-mugen's case-sensitive hosts need. The input is
//! never changed, and nothing shipped with a game is run.
//!
//! - [`command_line`]: the subcommands; [`import_pipeline`]: their steps, in order.
//! - Reading the input: [`source_format`] picks a [`game_source`]: [`folder_source`],
//!   [`zip_source`], [`seven_zip_source`] or [`rar_source`], every one in pure Rust.
//!   [`entry_name`] refuses names that would land outside the output, and [`archive_limits`]
//!   archives that would fill a disk.
//! - [`content_tree`] holds what the input lists; [`game_root`] finds the game in it.
//! - [`character_archives`] unpacks the characters the select list names as archives
//!   ([`character_archive_name`]) into folders of their own name.
//! - [`references`] finds every file reference, following the game's files from
//!   `data/mugen.cfg`; [`resolution`] says what each reaches.
//! - [`confined_path`] keeps every path written inside the output.
//! - [`case_repair`] decides the renames and rewrites; [`line_rewrite`] writes paths again.
//! - [`import_plan`] holds all of it, [`file_policy`] what is copied, [`output_writer`] writes
//!   it, [`select_cache_step`] and [`manifest_step`] follow, and [`import_report`] says what
//!   was done.

mod archive_limits;
mod case_repair;
mod character_archive_name;
mod character_archives;
mod command_line;
mod confined_path;
mod content_tree;
mod file_replacement;
// The case-exact reading of a game folder the game's examples use, shared rather than copied.
#[allow(dead_code)]
#[path = "../../retro-mugen-game/examples/support/disk_files.rs"]
mod disk_files;
mod entry_name;
mod file_policy;
mod folder_source;
mod game_root;
mod game_source;
mod import_pipeline;
mod import_plan;
mod import_report;
mod line_rewrite;
mod manifest_step;
mod memory_destination;
mod output_writer;
mod rar_source;
mod references;
mod resolution;
mod resolved_path;
mod select_cache_step;
mod seven_zip_source;
mod source_format;
mod unix_file_type;
mod zip_end_record;
mod zip_source;

#[cfg(test)]
mod tests;

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    import_pipeline::run(command_line::CommandLine::parse().command)
}
