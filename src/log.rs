use core::fmt::{self, Arguments, Write};

use crate::style::{Color, ColorMode, Theme, write_colored};

/// Log severity, ordered from least to most severe.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    /// Very detailed diagnostic output.
    Trace,
    /// Diagnostic output.
    Debug,
    /// Informational output.
    Info,
    /// A recoverable problem.
    Warning,
    /// An error.
    Error,
}

impl LogLevel {
    const fn label(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }

    const fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Trace => theme.trace,
            Self::Debug => theme.debug,
            Self::Info => theme.info,
            Self::Warning => theme.warning,
            Self::Error => theme.error,
        }
    }
}

/// Configurable allocation-free logger for any [`fmt::Write`] destination.
///
/// Pass a serial writer to [`write`](Self::write), or use [`print`](Self::print)
/// for the configured framebuffer terminal. The caller owns the destination.
/// Filtering is inclusive: a minimum of [`LogLevel::Info`] includes warnings
/// and errors. The caller is responsible for timestamps and synchronization.
///
/// ```
/// use wuu::{LogLevel, Logger};
///
/// let mut logger = Logger::new(LogLevel::Info);
/// let mut output = String::new();
/// logger.write(&mut output, LogLevel::Debug, format_args!("hidden")).unwrap();
/// logger.write(&mut output, LogLevel::Warning, format_args!("Retry {}", 2)).unwrap();
/// logger.set_minimum(None);
/// logger.write(&mut output, LogLevel::Error, format_args!("disabled")).unwrap();
/// assert_eq!(output, "[WARNING] Retry 2\n");
/// ```
pub struct Logger {
    minimum: Option<LogLevel>,
    theme: Theme,
    mode: ColorMode,
}

impl Logger {
    /// Creates a plain-text logger with the given minimum severity.
    #[must_use]
    pub fn new(minimum: LogLevel) -> Self {
        Self {
            minimum: Some(minimum),
            theme: Theme::default(),
            mode: ColorMode::Plain,
        }
    }

    /// Sets the minimum level, or disables output with `None`.
    pub const fn set_minimum(&mut self, minimum: Option<LogLevel>) {
        self.minimum = minimum;
    }

    /// Applies a theme and selects whether to emit ANSI colors.
    #[must_use]
    pub const fn with_theme(mut self, theme: Theme, mode: ColorMode) -> Self {
        self.theme = theme;
        self.mode = mode;
        self
    }

    /// Returns whether a level passes the current filter.
    #[must_use]
    pub fn enabled(&self, level: LogLevel) -> bool {
        self.minimum.is_some_and(|minimum| level >= minimum)
    }

    /// Writes a formatted log line if the level is enabled.
    ///
    /// Formatting and destination errors are returned to the caller.
    pub fn write<W: Write>(
        &self,
        output: &mut W,
        level: LogLevel,
        args: Arguments<'_>,
    ) -> fmt::Result {
        if self.enabled(level) {
            output.write_char('[')?;
            write_colored(output, level.label(), level.color(&self.theme), self.mode)?;
            output.write_str("] ")?;
            output.write_fmt(args)?;
            output.write_char('\n')?;
        }
        Ok(())
    }

    /// Prints a formatted log line to the configured terminal when enabled.
    ///
    /// Does nothing if the level is disabled or no terminal is configured.
    /// Formatting errors are ignored; use [`write`](Self::write) to receive them.
    pub fn print(&self, level: LogLevel, args: Arguments<'_>) {
        if self.enabled(level)
            && let Some(term) = crate::TERMINAL.lock().as_mut()
        {
            let _ = self.write(
                &mut crate::framebuffer::TerminalWriter::new(term),
                level,
                args,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LogLevel, Logger};
    use crate::{Color, ColorMode, Theme};
    use core::fmt;

    #[test]
    fn filters_and_disables_logs() {
        let mut logger = Logger::new(LogLevel::Info);
        let mut output = String::new();
        logger
            .write(&mut output, LogLevel::Debug, format_args!("hidden"))
            .unwrap();
        logger
            .write(&mut output, LogLevel::Info, format_args!("objects: {}", 4))
            .unwrap();
        logger.set_minimum(None);
        logger
            .write(&mut output, LogLevel::Error, format_args!("hidden"))
            .unwrap();
        assert_eq!(output, "[INFO] objects: 4\n");
    }

    #[test]
    fn uses_theme_and_propagates_writer_errors() {
        let logger = Logger::new(LogLevel::Trace).with_theme(
            Theme {
                error: Color::Blue,
                ..Theme::default()
            },
            ColorMode::Ansi,
        );
        let mut output = String::new();
        logger
            .write(&mut output, LogLevel::Error, format_args!("failed"))
            .unwrap();
        assert_eq!(output, "[\x1b[34mERROR\x1b[0m] failed\n");

        struct Broken;
        impl fmt::Write for Broken {
            fn write_str(&mut self, _: &str) -> fmt::Result {
                Err(fmt::Error)
            }
        }
        assert!(
            logger
                .write(&mut Broken, LogLevel::Info, format_args!("failed"))
                .is_err()
        );
    }
}
