use core::fmt::{self, Write};

use crate::style::{Color, ColorMode, Theme, write_colored};

const DEFAULT_FRAMES: &[&str] = &["|", "/", "-", "\\"];

/// An event-driven, allocation-free spinner.
///
/// The application controls the timing and calls [`tick`](Self::tick) to
/// advance. Rendering does not advance the frame. The writer emits an ANSI
/// clear-line sequence even when marker colors are disabled.
///
/// ```
/// use wuu::Spinner;
///
/// let mut spinner = Spinner::new("Loading");
/// let mut output = String::new();
/// spinner.write_to(&mut output).unwrap();
/// spinner.tick();
/// spinner.write_to(&mut output).unwrap();
/// spinner.write_finish(&mut output, "Done").unwrap();
/// assert_eq!(output, "\r\x1b[2K| Loading\r\x1b[2K/ Loading\r\x1b[2KDone\n");
/// ```
pub struct Spinner<'a> {
    message: &'a str,
    frames: &'a [&'a str],
    frame: usize,
    color: Color,
    mode: ColorMode,
}

/// The spinner's frame list must not be empty.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EmptySpinnerFrames;

impl<'a> Spinner<'a> {
    /// Creates a spinner with four ASCII frames and no color.
    #[must_use]
    pub const fn new(message: &'a str) -> Self {
        Self {
            message,
            frames: DEFAULT_FRAMES,
            frame: 0,
            color: Color::Cyan,
            mode: ColorMode::Plain,
        }
    }

    /// Replaces the borrowed animation frames and resets to the first frame.
    ///
    /// # Errors
    ///
    /// Returns [`EmptySpinnerFrames`] if `frames` is empty.
    pub const fn with_frames(mut self, frames: &'a [&'a str]) -> Result<Self, EmptySpinnerFrames> {
        if frames.is_empty() {
            return Err(EmptySpinnerFrames);
        }
        self.frames = frames;
        self.frame = 0;
        Ok(self)
    }

    /// Applies a theme to the spinner marker.
    #[must_use]
    pub const fn with_theme(mut self, theme: &Theme, mode: ColorMode) -> Self {
        self.color = theme.spinner;
        self.mode = mode;
        self
    }

    /// Advances to the next frame, wrapping at the end.
    pub const fn tick(&mut self) {
        self.frame = (self.frame + 1) % self.frames.len();
    }

    /// Redraws the active line using an ANSI clear-line sequence.
    pub fn write_to<W: Write>(&self, output: &mut W) -> fmt::Result {
        output.write_str("\r\x1b[2K")?;
        write_colored(output, self.frames[self.frame], self.color, self.mode)?;
        if !self.message.is_empty() {
            write!(output, " {}", self.message)?;
        }
        Ok(())
    }

    /// Clears the spinner and writes a final line.
    pub fn write_finish<W: Write>(&self, output: &mut W, message: &str) -> fmt::Result {
        writeln!(output, "\r\x1b[2K{message}")
    }

    /// Redraws the spinner on the configured terminal.
    pub fn print(&self) {
        if let Some(term) = crate::TERMINAL.lock().as_mut() {
            let _ = self.write_to(&mut crate::framebuffer::TerminalWriter::new(term));
        }
    }

    /// Clears the spinner and prints a final line on the configured terminal.
    pub fn finish(&self, message: &str) {
        if let Some(term) = crate::TERMINAL.lock().as_mut() {
            let _ = self.write_finish(&mut crate::framebuffer::TerminalWriter::new(term), message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EmptySpinnerFrames, Spinner};
    use crate::{Color, ColorMode, Theme};

    #[test]
    fn cycles_and_replaces_the_spinner_line() {
        let mut spinner = Spinner::new("Fetching").with_frames(&[".", "o"]).unwrap();
        let mut output = String::new();
        spinner.write_to(&mut output).unwrap();
        spinner.tick();
        spinner.write_to(&mut output).unwrap();
        spinner.tick();
        spinner.write_finish(&mut output, "Done").unwrap();
        assert_eq!(
            output,
            "\r\x1b[2K. Fetching\r\x1b[2Ko Fetching\r\x1b[2KDone\n"
        );
        output.clear();
        spinner.write_to(&mut output).unwrap();
        assert_eq!(output, "\r\x1b[2K. Fetching");
        spinner.tick();
        let spinner = spinner.with_frames(&["x"]).unwrap();
        output.clear();
        spinner.write_to(&mut output).unwrap();
        assert_eq!(output, "\r\x1b[2Kx Fetching");
        assert!(matches!(
            Spinner::new("").with_frames(&[]),
            Err(EmptySpinnerFrames)
        ));
    }

    #[test]
    fn uses_themed_marker_color() {
        let theme = Theme {
            spinner: Color::Red,
            ..Theme::default()
        };
        let mut output = String::new();
        Spinner::new("work")
            .with_theme(&theme, ColorMode::Ansi)
            .write_to(&mut output)
            .unwrap();
        assert_eq!(output, "\r\x1b[2K\x1b[31m|\x1b[0m work");
    }
}
