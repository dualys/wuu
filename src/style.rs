use core::fmt::{self, Write};

/// Whether terminal output should include ANSI color sequences.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ColorMode {
    /// Plain text without escape sequences.
    Plain,
    /// ANSI color escape sequences.
    Ansi,
}

/// Basic ANSI foreground colors.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Color {
    /// Black.
    Black,
    /// Green, commonly used for additions and success.
    Green,
    /// Red, commonly used for removals and errors.
    Red,
    /// Yellow, commonly used for warnings and changes.
    Yellow,
    /// Cyan, commonly used for headings and metadata.
    Cyan,
    /// Blue.
    Blue,
    /// Magenta.
    Magenta,
    /// White.
    White,
}

impl Color {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Black => "\x1b[30m",
            Self::Green => "\x1b[32m",
            Self::Red => "\x1b[31m",
            Self::Yellow => "\x1b[33m",
            Self::Cyan => "\x1b[36m",
            Self::Blue => "\x1b[34m",
            Self::Magenta => "\x1b[35m",
            Self::White => "\x1b[37m",
        }
    }
}

/// Visual settings shared by themed messages, logs, spinners, tables and trees.
///
/// Themes are applied explicitly; existing unthemed APIs keep their defaults.
///
/// ```
/// use wuu::{Color, ColorMode, MessageLevel, Theme, write_themed_message};
///
/// let theme = Theme { info: Color::Blue, ..Theme::default() };
/// let mut output = String::new();
/// write_themed_message(&mut output, MessageLevel::Info, "Ready", &theme, ColorMode::Ansi)
///     .unwrap();
/// assert_eq!(output, "[\x1b[34mINFO\x1b[0m] Ready\n");
/// ```
#[derive(Copy, Clone)]
pub struct Theme {
    /// Informational messages and logs.
    pub info: Color,
    /// Successful messages.
    pub success: Color,
    /// Warnings.
    pub warning: Color,
    /// Errors.
    pub error: Color,
    /// Debug log labels.
    pub debug: Color,
    /// Trace log labels.
    pub trace: Color,
    /// Spinner marker.
    pub spinner: Color,
    /// Table borders.
    pub table: crate::table::TableStyle,
    /// Tree connectors.
    pub tree: crate::tree::TreeStyle,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            info: Color::Cyan,
            success: Color::Green,
            warning: Color::Yellow,
            error: Color::Red,
            debug: Color::Blue,
            trace: Color::Magenta,
            spinner: Color::Cyan,
            table: crate::table::TableStyle::Ascii,
            tree: crate::tree::TreeStyle::Ascii,
        }
    }
}

/// Writes text with optional ANSI color, resetting the style afterward.
pub fn write_colored<W: Write>(
    output: &mut W,
    text: &str,
    color: Color,
    mode: ColorMode,
) -> fmt::Result {
    if mode == ColorMode::Ansi {
        output.write_str(color.code())?;
        output.write_str(text)?;
        output.write_str("\x1b[0m")
    } else {
        output.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::{Color, ColorMode, write_colored};

    #[test]
    fn color_can_be_disabled() {
        let mut output = String::new();
        write_colored(&mut output, "+file", Color::Green, ColorMode::Plain).unwrap();
        assert_eq!(output, "+file");
    }

    #[test]
    fn ansi_style_is_reset_after_text() {
        let mut output = String::new();
        write_colored(&mut output, "+file", Color::Green, ColorMode::Ansi).unwrap();
        assert_eq!(output, "\x1b[32m+file\x1b[0m");
    }

    #[test]
    fn theme_configures_messages_tables_and_trees() {
        use crate::{
            MessageLevel, Table, TableStyle, Tree, TreeNode, TreeStyle, write_themed_message,
        };

        let theme = super::Theme {
            info: super::Color::Magenta,
            table: TableStyle::Rounded,
            tree: TreeStyle::Unicode,
            ..super::Theme::default()
        };
        let mut output = String::new();
        write_themed_message(
            &mut output,
            MessageLevel::Info,
            "hello",
            &theme,
            ColorMode::Ansi,
        )
        .unwrap();
        assert_eq!(output, "[\x1b[35mINFO\x1b[0m] hello\n");
        output.clear();
        Table::new(&["A"], &[])
            .with_theme(&theme)
            .write_to(&mut output)
            .unwrap();
        assert!(output.starts_with("╭"));
        output.clear();
        let children = [TreeNode::new("child")];
        let roots = [TreeNode::with_children("root", &children)];
        Tree::new(&roots)
            .with_theme(&theme)
            .write_to(&mut output)
            .unwrap();
        assert_eq!(output, "root\n└── child\n");
    }
}
