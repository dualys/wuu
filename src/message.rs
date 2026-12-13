use core::fmt::{self, Arguments, Write};

use crate::style::{Color, ColorMode, write_colored};

/// Severity label used for concise status messages.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum MessageLevel {
    /// General progress or informational output.
    Info,
    /// A completed operation.
    Success,
    /// A recoverable problem or condition needing attention.
    Warning,
    /// An operation failed.
    Error,
}

impl MessageLevel {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Success => "SUCCESS",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }

    const fn color(self) -> Color {
        match self {
            Self::Info => Color::Cyan,
            Self::Success => Color::Green,
            Self::Warning => Color::Yellow,
            Self::Error => Color::Red,
        }
    }

    const fn status(self) -> &'static str {
        match self {
            Self::Info => "MESSAGE",
            Self::Success => "SUCCESS",
            Self::Warning => "WARNING",
            Self::Error => "FAILURE",
        }
    }

    const fn marker(self) -> char {
        match self {
            Self::Info | Self::Success => '*',
            Self::Warning | Self::Error => '!',
        }
    }
}

/// Writes a labeled message and newline to any [`fmt::Write`] destination.
///
/// This is useful for testing or composing VCS output without requiring the
/// global terminal to be configured.
pub fn write_message<W: Write>(output: &mut W, level: MessageLevel, message: &str) -> fmt::Result {
    writeln!(output, "[{}] {}", level.label(), message)
}

/// Prints a labeled message and newline to the configured terminal.
///
/// If no terminal is configured, no output is produced.
pub fn print_message(level: MessageLevel, message: &str) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let _ = write_message(
            &mut crate::framebuffer::TerminalWriter::new(term),
            level,
            message,
        );
    }
}

/// Writes a labeled message using the selected color mode.
pub fn write_styled_message<W: Write>(
    output: &mut W,
    level: MessageLevel,
    message: &str,
    mode: ColorMode,
) -> fmt::Result {
    output.write_char('[')?;
    write_colored(output, level.label(), level.color(), mode)?;
    writeln!(output, "] {message}")
}

/// Writes a labeled message using colors from an explicitly selected theme.
pub fn write_themed_message<W: Write>(
    output: &mut W,
    level: MessageLevel,
    message: &str,
    theme: &crate::style::Theme,
    mode: ColorMode,
) -> fmt::Result {
    let color = match level {
        MessageLevel::Info => theme.info,
        MessageLevel::Success => theme.success,
        MessageLevel::Warning => theme.warning,
        MessageLevel::Error => theme.error,
    };
    output.write_char('[')?;
    write_colored(output, level.label(), color, mode)?;
    writeln!(output, "] {message}")
}

/// Prints a labeled message using the selected color mode.
pub fn print_styled_message(level: MessageLevel, message: &str, mode: ColorMode) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let _ = write_styled_message(
            &mut crate::framebuffer::TerminalWriter::new(term),
            level,
            message,
            mode,
        );
    }
}

/// Writes an OpenRC-style successful status line.
///
/// `width` is the maximum line width in terminal columns. Long text is
/// truncated with `~`.
pub fn write_ok<W: Write>(
    output: &mut W,
    description: &str,
    width: usize,
    mode: ColorMode,
) -> fmt::Result {
    write_status(output, '*', description, "ok", width, Color::Green, mode)
}

/// Writes an OpenRC-style failed status line.
///
/// `width` is the maximum line width in terminal columns. Long text is
/// truncated with `~`.
pub fn write_ko<W: Write>(
    output: &mut W,
    description: &str,
    width: usize,
    mode: ColorMode,
) -> fmt::Result {
    write_status(output, '!', description, "ko", width, Color::Red, mode)
}

/// Writes an OpenRC-style successful status line with custom status text.
///
/// `width` is the maximum line width in terminal columns. Long text is
/// truncated with `~`.
pub fn write_ok_custom<W: Write>(
    output: &mut W,
    description: &str,
    status: &str,
    width: usize,
    mode: ColorMode,
) -> fmt::Result {
    write_status(output, '*', description, status, width, Color::Green, mode)
}

/// Writes an OpenRC-style failed status line with custom status text.
///
/// `width` is the maximum line width in terminal columns. Long text is
/// truncated with `~`.
pub fn write_ko_custom<W: Write>(
    output: &mut W,
    description: &str,
    status: &str,
    width: usize,
    mode: ColorMode,
) -> fmt::Result {
    write_status(output, '!', description, status, width, Color::Red, mode)
}

/// Prints an OpenRC-style successful status line to the configured terminal.
pub fn ok(description: &str) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let width = term.columns();
        let _ = write_ok(
            &mut crate::framebuffer::TerminalWriter::new(term),
            description,
            width,
            ColorMode::Ansi,
        );
    }
}

/// Prints an OpenRC-style failed status line to the configured terminal.
pub fn ko(description: &str) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let width = term.columns();
        let _ = write_ko(
            &mut crate::framebuffer::TerminalWriter::new(term),
            description,
            width,
            ColorMode::Ansi,
        );
    }
}

/// Prints an OpenRC-style successful status line with custom status text.
pub fn ok_custom(description: &str, status: &str) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let width = term.columns();
        let _ = write_ok_custom(
            &mut crate::framebuffer::TerminalWriter::new(term),
            description,
            status,
            width,
            ColorMode::Ansi,
        );
    }
}

/// Prints an OpenRC-style failed status line with custom status text.
pub fn ko_custom(description: &str, status: &str) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let width = term.columns();
        let _ = write_ko_custom(
            &mut crate::framebuffer::TerminalWriter::new(term),
            description,
            status,
            width,
            ColorMode::Ansi,
        );
    }
}

/// Writes an OpenRC-style status line to a formatter.
///
/// `marker` is rendered as `*` when it is `'*'`, or `!` otherwise. `width`
/// limits the line in terminal columns, excluding the newline. Descriptions
/// and status labels are truncated with `~` when needed. If the full label
/// and frame cannot fit, only the possibly truncated label is written.
/// Control characters in the text are replaced with spaces.
///
/// `color` applies to the marker and status label only when `mode` is ANSI.
/// Formatting errors from `output` are returned to the caller.
pub fn write_status<W: Write>(
    output: &mut W,
    marker: char,
    description: &str,
    status: &str,
    width: usize,
    color: Color,
    mode: ColorMode,
) -> fmt::Result {
    write_status_args(
        output,
        marker,
        format_args!("{description}"),
        status,
        width,
        color,
        mode,
    )
}

/// Prints a formatted, ANSI-colored message without allocating.
///
/// This function is intended for the exported level macros.
#[doc(hidden)]
pub fn print_formatted_message(level: MessageLevel, args: Arguments<'_>) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let _ = write_formatted_message(
            &mut crate::framebuffer::TerminalWriter::new(term),
            level,
            args,
        );
    }
}

/// Prints a formatted message as an OpenRC-style status line.
///
/// The message is formatted twice into the terminal: first to count its
/// terminal columns for alignment, then to render it without allocating.
#[doc(hidden)]
pub fn print_formatted_status(level: MessageLevel, args: Arguments<'_>) {
    if let Some(term) = crate::TERMINAL.lock().as_mut() {
        let width = term.columns();
        let _ = write_formatted_status(
            &mut crate::framebuffer::TerminalWriter::new(term),
            level,
            args,
            width,
            ColorMode::Ansi,
        );
    }
}

/// Writes a formatted OpenRC-style status line for `level`.
///
/// The `width`, truncation and control-character rules are the same as
/// [`write_status`]. Formatting may be performed twice: once to measure the
/// description and once to write it. Errors from formatting or `output` are
/// returned to the caller.
///
/// ```
/// use wuu::{ColorMode, MessageLevel};
/// use wuu::message::write_formatted_status;
///
/// let mut output = String::new();
/// write_formatted_status(
///     &mut output, MessageLevel::Success, format_args!("Built {}", 3),
///     24, ColorMode::Plain,
/// ).unwrap();
/// assert_eq!(output, "* Built 3    [ SUCCESS ]\n");
/// ```
pub fn write_formatted_status<W: Write>(
    output: &mut W,
    level: MessageLevel,
    args: Arguments<'_>,
    width: usize,
    mode: ColorMode,
) -> fmt::Result {
    write_status_args(
        output,
        level.marker(),
        args,
        level.status(),
        width,
        level.color(),
        mode,
    )
}

fn write_status_args<W: Write>(
    output: &mut W,
    marker: char,
    args: Arguments<'_>,
    status: &str,
    width: usize,
    color: Color,
    mode: ColorMode,
) -> fmt::Result {
    let full_status_width = crate::text::width(status);
    let compact = width < 8usize.saturating_add(full_status_width);
    let status_budget = if compact { width } else { width - 8 };
    let status_truncated = full_status_width > status_budget;
    let status_prefix = crate::text::prefix(
        status,
        status_budget.saturating_sub(usize::from(status_truncated)),
    );
    let status_marker = status_truncated && status_budget > 0;
    let status_width = crate::text::width(status_prefix) + usize::from(status_marker);

    if !compact {
        let mut counter = WidthCounter(0);
        counter.write_fmt(args)?;
        let description_budget = width - 8 - status_width;
        let description_truncated = counter.0 > description_budget;
        let content_budget = description_budget.saturating_sub(usize::from(description_truncated));

        let marker_text = if marker == '*' { "*" } else { "!" };
        write_colored(output, marker_text, color, mode)?;
        output.write_char(' ')?;
        let mut description = LimitedText {
            output,
            remaining: content_budget,
            written: 0,
            stopped: false,
        };
        description.write_fmt(args)?;
        let description_width = description.written;
        if description_truncated && description_budget > 0 {
            output.write_char('~')?;
        }
        let used = description_width + usize::from(description_truncated && description_budget > 0);
        for _ in used..description_budget {
            output.write_char(' ')?;
        }
        output.write_str("  [ ")?;
    }

    if mode == ColorMode::Ansi {
        output.write_str(color.code())?;
    }
    crate::text::write_text(output, status_prefix)?;
    if status_marker {
        output.write_char('~')?;
    }
    if mode == ColorMode::Ansi {
        output.write_str("\x1b[0m")?;
    }
    if !compact {
        output.write_str(" ]")?;
    }
    output.write_char('\n')
}

struct LimitedText<'a, W> {
    output: &'a mut W,
    remaining: usize,
    written: usize,
    stopped: bool,
}

impl<W: Write> Write for LimitedText<'_, W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if !self.stopped {
            let extra = leading_emoji_selector_width(text);
            if extra > self.remaining {
                self.stopped = true;
                return Ok(());
            }
            let prefix = crate::text::prefix(text, self.remaining - extra);
            crate::text::write_text(self.output, prefix)?;
            let width = crate::text::width(prefix) + if prefix.is_empty() { 0 } else { extra };
            self.remaining -= width;
            self.written += width;
            self.stopped = prefix.len() < text.len();
        }
        Ok(())
    }
}

struct WidthCounter(usize);

impl Write for WidthCounter {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0 = self
            .0
            .saturating_add(crate::text::width(text))
            .saturating_add(leading_emoji_selector_width(text));
        Ok(())
    }
}

fn leading_emoji_selector_width(text: &str) -> usize {
    // A selector split from its preceding character can increase its width.
    usize::from(text.starts_with('\u{fe0f}'))
}

/// Writes a formatted `[LEVEL]` message and newline using ANSI label colors.
///
/// Unlike [`write_formatted_status`], this does not align or truncate the
/// message. Formatting and destination errors are returned to the caller.
pub fn write_formatted_message<W: Write>(
    output: &mut W,
    level: MessageLevel,
    args: Arguments<'_>,
) -> fmt::Result {
    output.write_char('[')?;
    write_colored(output, level.label(), level.color(), ColorMode::Ansi)?;
    output.write_str("] ")?;
    output.write_fmt(args)?;
    output.write_char('\n')
}

/// Prints an informational message to the configured terminal.
///
/// Formatting follows [`core::format_args!`]; no heap allocation is needed.
#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        $crate::message::print_formatted_status(
            $crate::MessageLevel::Info,
            core::format_args!($($arg)*),
        )
    };
}

/// Prints a success message to the configured terminal.
#[macro_export]
macro_rules! success {
    ($($arg:tt)*) => {
        $crate::message::print_formatted_status(
            $crate::MessageLevel::Success,
            core::format_args!($($arg)*),
        )
    };
}

/// Prints a warning message to the configured terminal.
#[macro_export]
macro_rules! warning {
    ($($arg:tt)*) => {
        $crate::message::print_formatted_status(
            $crate::MessageLevel::Warning,
            core::format_args!($($arg)*),
        )
    };
}

/// Prints an error message to the configured terminal.
#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        $crate::message::print_formatted_status(
            $crate::MessageLevel::Error,
            core::format_args!($($arg)*),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::{
        MessageLevel, write_formatted_message, write_formatted_status, write_ko, write_ko_custom,
        write_message, write_ok, write_ok_custom, write_styled_message,
    };
    use crate::style::ColorMode;

    #[test]
    fn writes_labeled_messages() {
        let mut output = String::new();
        write_message(&mut output, MessageLevel::Success, "Commit created").unwrap();
        assert_eq!(output, "[SUCCESS] Commit created\n");
    }

    #[test]
    fn writes_styled_message_without_color_when_requested() {
        let mut output = String::new();
        write_styled_message(
            &mut output,
            MessageLevel::Error,
            "Checkout failed",
            ColorMode::Plain,
        )
        .unwrap();
        assert_eq!(output, "[ERROR] Checkout failed\n");
    }

    #[test]
    fn formats_level_message_without_allocation() {
        let mut output = String::new();
        write_formatted_message(
            &mut output,
            MessageLevel::Success,
            format_args!("Created commit {}", "abc123"),
        )
        .unwrap();
        assert_eq!(output, "[\x1b[32mSUCCESS\x1b[0m] Created commit abc123\n");
    }

    #[test]
    fn formats_level_macros_as_openrc_status_lines() {
        let mut output = String::new();
        for (level, message) in [
            (MessageLevel::Info, "Scanning 12 files"),
            (MessageLevel::Success, "Commit a1b2c3d created"),
            (MessageLevel::Warning, "2 files are unstaged"),
            (MessageLevel::Error, "Could not open config.wuu"),
        ] {
            write_formatted_status(
                &mut output,
                level,
                format_args!("{message}"),
                50,
                ColorMode::Plain,
            )
            .unwrap();
        }

        assert_eq!(
            output,
            concat!(
                "* Scanning 12 files                    [ MESSAGE ]\n",
                "* Commit a1b2c3d created               [ SUCCESS ]\n",
                "! 2 files are unstaged                 [ WARNING ]\n",
                "! Could not open config.wuu            [ FAILURE ]\n",
            )
        );
    }

    #[test]
    fn writes_openrc_style_status_lines() {
        let mut output = String::new();
        write_ok(&mut output, "Build", 25, ColorMode::Plain).unwrap();
        write_ko(&mut output, "Network", 25, ColorMode::Plain).unwrap();
        write_ok_custom(&mut output, "Service", "started", 25, ColorMode::Plain).unwrap();
        write_ko_custom(&mut output, "Config", "invalid", 25, ColorMode::Plain).unwrap();

        assert_eq!(
            output,
            "* Build            [ ok ]\n\
! Network          [ ko ]\n\
* Service     [ started ]\n\
! Config      [ invalid ]\n"
        );
    }

    #[test]
    fn truncates_long_descriptions_and_custom_statuses() {
        let mut output = String::new();
        write_ok(&mut output, "A very long description", 20, ColorMode::Plain).unwrap();
        write_ko_custom(&mut output, "desc", "unavailable", 12, ColorMode::Plain).unwrap();
        write_ko_custom(&mut output, "desc", "unavailable", 4, ColorMode::Plain).unwrap();
        assert_eq!(output, "* A very lo~  [ ok ]\nunavailable\nuna~\n");
    }

    #[test]
    fn custom_status_supports_empty_text_and_minimum_width() {
        let mut output = String::new();
        write_ok_custom(&mut output, "Ready", "", 0, ColorMode::Plain).unwrap();
        assert_eq!(output, "\n");
    }

    #[test]
    fn ansi_status_colors_match_the_result_and_reset() {
        let mut output = String::new();
        write_ok_custom(&mut output, "Service", "ready", 27, ColorMode::Ansi).unwrap();
        write_ko_custom(&mut output, "Network", "offline", 27, ColorMode::Ansi).unwrap();

        assert_eq!(
            output,
            "\x1b[32m*\x1b[0m Service         [ \x1b[32mready\x1b[0m ]\n\
\x1b[31m!\x1b[0m Network       [ \x1b[31moffline\x1b[0m ]\n"
        );
    }

    #[test]
    fn status_line_matches_requested_width_for_single_column_text() {
        let mut output = String::new();
        write_ko_custom(&mut output, "Network", "offline", 30, ColorMode::Plain).unwrap();

        assert_eq!(output.lines().next().unwrap().chars().count(), 30);
    }

    #[test]
    fn status_lines_align_wide_characters_by_display_width() {
        use unicode_width::UnicodeWidthStr;

        let mut output = String::new();
        write_ok_custom(&mut output, "服務", "好", 25, ColorMode::Plain).unwrap();
        write_formatted_status(
            &mut output,
            MessageLevel::Success,
            format_args!("服務 {}", "好"),
            25,
            ColorMode::Plain,
        )
        .unwrap();
        for line in output.lines() {
            assert_eq!(line.width(), 25, "{line:?}");
        }
    }

    #[test]
    fn formatted_statuses_fit_even_narrow_widths() {
        use unicode_width::UnicodeWidthStr;

        for width in 0..24 {
            let mut output = String::new();
            write_formatted_status(
                &mut output,
                MessageLevel::Error,
                format_args!("界界 long\nmessage {}", 42),
                width,
                ColorMode::Plain,
            )
            .unwrap();
            assert_eq!(output.lines().count(), 1);
            assert!(
                output.trim_end_matches('\n').width() <= width,
                "{width}: {output:?}"
            );
        }

        let mut output = String::new();
        write_ok(&mut output, "Description", 8, ColorMode::Plain).unwrap();
        assert_eq!(output, "ok\n");
    }

    #[test]
    fn formatted_status_fits_when_emoji_sequence_spans_arguments() {
        use unicode_width::UnicodeWidthStr;

        let heart = "❤";
        let variation = "\u{fe0f}";
        let mut output = String::new();
        write_formatted_status(
            &mut output,
            MessageLevel::Info,
            format_args!("{heart}{variation}"),
            20,
            ColorMode::Plain,
        )
        .unwrap();
        assert!(output.trim_end_matches('\n').width() <= 20, "{output:?}");
    }

    #[test]
    fn terminal_status_lines_start_at_the_left_edge() {
        use core::fmt::Write;
        use os_terminal::{Terminal, font::BitmapFont};

        let _guard = crate::framebuffer::TERMINAL_TEST_LOCK.lock();
        let width_px = 320;
        let height_px = 400;
        let mut actual = vec![0u32; width_px * height_px];
        let mut expected = vec![0u32; width_px * height_px];
        let screen = |pixels: &mut [u32]| {
            // SAFETY: Each backing buffer stays alive and exclusively owned
            // until its corresponding terminal is dropped below.
            unsafe {
                crate::ScreenData::from_raw_parts(
                    pixels.as_mut_ptr().cast(),
                    pixels.len() * 4,
                    width_px,
                    height_px,
                    width_px * 4,
                )
            }
            .unwrap()
        };
        let terminal = Terminal::new(screen(&mut actual), Box::new(BitmapFont));
        let columns = terminal.columns();
        *crate::TERMINAL.lock() = Some(terminal);

        crate::println!("Before");
        let headers = ["Name"];
        let row = ["test"];
        let rows: [&[&str]; 1] = [&row];
        crate::Table::new(&headers, &rows).print();
        let mut progress = crate::ProgressBar::new(1);
        progress.set_width(10);
        progress.print();
        progress.set_width(2);
        progress.finish();
        super::ok("Build");
        super::ko("Network");
        super::ok_custom("Service", "ready");
        super::ko_custom("Config", "invalid");
        super::print_formatted_status(MessageLevel::Info, format_args!("Next"));
        let terminal = crate::TERMINAL.lock().take();

        let mut reference = Terminal::new(screen(&mut expected), Box::new(BitmapFont));
        reference
            .write_str("Before\r\n+------+\r\n| Name |\r\n+------+\r\n| test |\r\n+------+\r\n")
            .unwrap();
        reference
            .write_str("\r\x1b[2K[          ]   0%\r\x1b[2K[  ]   0%\r\n")
            .unwrap();
        for (marker, description, status, color) in [
            ("*", "Build", "ok", 32),
            ("!", "Network", "ko", 31),
            ("*", "Service", "ready", 32),
            ("!", "Config", "invalid", 31),
            ("*", "Next", "MESSAGE", 36),
        ] {
            let padding = columns.saturating_sub(8 + description.len() + status.len());
            write!(
                reference,
                "\x1b[{color}m{marker}\x1b[0m {description} {:padding$} [ \x1b[{color}m{status}\x1b[0m ]\r\n",
                ""
            )
            .unwrap();
        }
        drop(terminal);
        drop(reference);
        assert_eq!(actual, expected);
    }
}
