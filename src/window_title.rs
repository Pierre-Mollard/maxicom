//! The title maxicom gives the window it runs in (MAX-328): the link's name, so a tab or a tmux
//! pane tells it, and tmux knows maxicom runs there, over ssh too, where it sees no process
use std::io::{self, Write, stdout};

/// The title the window has from maxicom, none while it keeps its own
#[derive(Default)]
pub struct WindowTitle {
    shown: Option<String>,
}

impl WindowTitle {
    /// The window given `title`, its own back with none; nothing written when it has it already
    pub fn set(&mut self, title: Option<String>) -> io::Result<()> {
        if title == self.shown {
            return Ok(());
        }
        let mut out = stdout();
        out.write_all(change(self.shown.as_deref(), title.as_deref()).as_bytes())?;
        self.shown = title;
        out.flush()
    }
}

/// The sequences that bring the title from `from` to `to`, none for the window's own: kept
/// before the first one (`22 t`) and given back (`23 t`) after an empty one, which a terminal
/// that can't keep titles takes as its default
fn change(from: Option<&str>, to: Option<&str>) -> String {
    let keep = if from.is_none() { "\x1b[22;2t" } else { "" };
    match to {
        Some(title) => {
            let title: String = title.chars().filter(|c| !c.is_control()).collect();
            format!("{keep}\x1b]2;{title}\x1b\\")
        }
        None if from.is_some() => "\x1b]2;\x1b\\\x1b[23;2t".to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
#[path = "tests/window_title.rs"]
mod tests;
