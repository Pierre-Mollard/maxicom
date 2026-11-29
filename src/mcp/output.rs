//! The device's bytes as lines for a model (MAX-296, `read_output`): decoded, the escape
//! sequences taken out, cut at their line ends, runs of the same line collapsed, and the
//! lines a filter asks for kept. No maxicom here, so it is tested alone
use std::borrow::Cow;

/// The lines of `bytes`, cleaned: UTF-8 (invalid bytes as U+FFFD), escape sequences and
/// control characters but tabs dropped. A carriage return alone starts the line again, as a
/// terminal draws it (a progress bar keeps its last state). The last line, its end not
/// received yet, is kept when not empty, and said by `partial`
pub fn lines(bytes: &[u8]) -> (Vec<String>, bool) {
    let text = String::from_utf8_lossy(bytes);
    let text = strip(&text);
    let mut lines: Vec<String> = text.split('\n').map(redrawn).collect();
    // after the last newline: the line still coming in, or nothing
    let partial = lines.last().is_some_and(|last| !last.is_empty());
    if !partial {
        lines.pop();
    }
    (lines, partial)
}

/// A line as a terminal leaves it: what follows its last lone carriage return, the one
/// before its newline dropped
fn redrawn(line: &str) -> String {
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.rsplit('\r').next().unwrap_or(line).to_string()
}

/// `text` without its escape sequences (CSI `ESC [ ... final`, OSC `ESC ] ... BEL` or
/// `ESC \`, `ESC ( B` and the two-byte ones) and its control characters, but tabs, newlines and
/// carriage returns
pub fn strip(text: &str) -> Cow<'_, str> {
    if !text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n'))
    {
        return Cow::Borrowed(text);
    }
    let mut kept = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => {
                    // parameters and intermediates, up to the final byte
                    for c in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']' | 'P' | '_' | '^') => {
                    // a string, up to BEL or ST (ESC \)
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || c == '\u{1b}' && chars.next_if_eq(&'\\').is_some() {
                            break;
                        }
                    }
                }
                // ESC, intermediates (a charset's `(`), and one final byte
                Some(c) if ('\u{20}'..='\u{2f}').contains(&c) => {
                    while chars
                        .next_if(|c| ('\u{20}'..='\u{2f}').contains(c))
                        .is_some()
                    {}
                    chars.next();
                }
                // ESC and one more byte
                _ => {}
            },
            '\t' | '\n' | '\r' => kept.push(c),
            c if c.is_control() => {}
            c => kept.push(c),
        }
    }
    Cow::Owned(kept)
}

/// The lines of `lines` holding one of `filter`'s texts; all of them with no filter
pub fn filtered(lines: Vec<String>, filter: &[String]) -> Vec<String> {
    if filter.is_empty() {
        return lines;
    }
    (lines.into_iter())
        .filter(|line| filter.iter().any(|text| line.contains(text.as_str())))
        .collect()
}

/// `lines` with each run of the same line given once, `… ×N` after it for a run of N > 1
pub fn collapsed(lines: Vec<String>) -> Vec<String> {
    let mut runs: Vec<(String, usize)> = Vec::new();
    for line in lines {
        match runs.last_mut() {
            Some((last, count)) if *last == line => *count += 1,
            _ => runs.push((line, 1)),
        }
    }
    (runs.into_iter())
        .map(|(line, count)| match count {
            1 => line,
            count => format!("{line} … ×{count}"),
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/mcp/output.rs"]
mod tests;
