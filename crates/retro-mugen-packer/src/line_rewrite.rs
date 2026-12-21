//! Writing paths again inside a file: only each path's bytes on its line change, so the file's
//! encoding, its comments, its other bytes and its line endings stay as they were.

use crate::case_repair::Rewrite;
use crate::references::SourceText;

/// `source`'s bytes with `rewrites`, all of them in this file, applied. Two rewrites of the same
/// bytes write the same path, as they come from one reference read in several languages.
pub fn rewritten_bytes(source: &SourceText, rewrites: &[&Rewrite]) -> Vec<u8> {
    let mut edits: Vec<(usize, usize, &str)> = rewrites
        .iter()
        .filter_map(|rewrite| {
            let start = source.line_start(rewrite.line)?;
            Some((
                start + rewrite.span.start,
                start + rewrite.span.end,
                rewrite.after.as_str(),
            ))
        })
        .collect();
    edits.sort_unstable();
    edits.dedup_by_key(|edit| (edit.0, edit.1));
    let mut bytes = source.bytes.clone();
    // From the end, so an edit doesn't move the ones before it.
    for (start, end, after) in edits.into_iter().rev() {
        bytes.splice(start..end, after.bytes());
    }
    bytes
}

/// `bytes` with `text` as a line of its own after line `line` (from 1), ended as that line is:
/// `\r\n` after a line ending so, else `\n`.
pub fn with_line_after(bytes: &[u8], line: u32, text: &str) -> Vec<u8> {
    let mut line_end = None;
    let mut seen = 0;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            seen += 1;
            if seen == line {
                line_end = Some(index);
                break;
            }
        }
    }
    let mut result = bytes.to_vec();
    match line_end {
        Some(newline) => {
            let crlf = newline > 0 && bytes[newline - 1] == b'\r';
            let ending = if crlf { "\r\n" } else { "\n" };
            result.splice(newline + 1..newline + 1, format!("{text}{ending}").into_bytes());
        }
        // The line is the last, without a line ending of its own.
        None => {
            let crlf = bytes.windows(2).any(|pair| pair == b"\r\n");
            let ending = if crlf { "\r\n" } else { "\n" };
            result.extend_from_slice(format!("{ending}{text}{ending}").as_bytes());
        }
    }
    result
}
