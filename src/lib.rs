#![cfg_attr(not(any(test, feature = "linux-keyboard")), no_std)]

pub mod drawing;
pub mod framebuffer;
pub mod model;
pub mod progress;
pub mod spinner;
pub mod stack_string;
pub mod style;

pub mod console;
pub mod cursor;
pub mod diff;
pub mod keyboard;
pub mod log;
pub mod message;
pub mod prompt;
pub mod serve;
pub mod table;
mod text;
pub mod tree;

pub use console::{Arg, Command, Console, MAX_CONSOLE_ARGS, ParseError};
pub use diff::Diff;
pub use drawing::{
    BOTTOM_LEFT_CORNER, BOTTOM_RIGHT_CORNER, DisplayMode, Draw, HORIZONTAL_LINE, LEFT_SPLITTER,
    POINT_CHAR, RIGHT_SPLITTER, TOP_LEFT_CORNER, TOP_RIGHT_CORNER, VERTICAL_LINE,
};
pub use framebuffer::ScreenData;
pub use framebuffer::TERMINAL;
pub use keyboard::{ASCII_KEY_TABLE, AsciiKeyDecoder};
pub use log::{LogLevel, Logger};
pub use message::{
    MessageLevel, ko, ko_custom, ok, ok_custom, print_message, print_styled_message, write_ko,
    write_ko_custom, write_message, write_ok, write_ok_custom, write_styled_message,
    write_themed_message,
};
pub use model::{Context, DropDownTerm, Panel, Status};
pub use noun::Noun;
pub use progress::ProgressBar;
pub use prompt::{Prompt, PromptError, PromptKey, PromptResult, PromptState, TEXT_CAPACITY};
pub use spinner::{EmptySpinnerFrames, Spinner};
pub use stack_string::StackString;
pub use style::{Color, ColorMode, Theme};
pub use table::{Table, TableStyle};
pub use tree::{Tree, TreeNode, TreeStyle};

/// High-level interface for clearing a display and rendering dashboards.
pub struct Wuu {
    context: Context,
}

/// Why an automatically sized dashboard could not be rendered.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DashboardError {
    /// No framebuffer terminal is configured.
    NoTerminal,
    /// Automatic sizing is only available for the server dashboard.
    UnsupportedContext,
    /// The terminal is too small for the dashboard or all requested panels.
    TerminalTooSmall,
}

impl Wuu {
    /// Creates an interface configured for the given display environment.
    #[must_use]
    pub const fn new(context: Context) -> Self {
        Self { context }
    }

    /// Changes the display environment used by this interface.
    pub const fn set_context(&mut self, context: Context) {
        self.context = context;
    }

    /// Clears the terminal screen and returns the cursor to the top-left corner.
    pub fn clear(&self) {
        cursor::clear_screen();
    }

    /// Renders a dashboard for the active display environment.
    ///
    /// Dashboard rendering is currently implemented only for the server
    /// context. The cursor is hidden during rendering and its position and
    /// visibility are restored afterward.
    pub fn render_dashboard(&self, system_title: &str, panels: &[Panel<'_>]) {
        cursor::with_hidden_cursor(|| {
            if let Context::Server { cols, rows } = self.context {
                serve::Serve::render_server_dashboard(cols, rows, system_title, panels);
            }
        });
    }

    /// Clears and renders the server dashboard using the current terminal size.
    ///
    /// Call this again after the host changes or replaces the terminal; Wuu
    /// does not own an event loop or resize the terminal backend itself.
    pub fn render_dashboard_auto(
        &self,
        system_title: &str,
        panels: &[Panel<'_>],
    ) -> Result<(), DashboardError> {
        if !matches!(self.context, Context::Server { .. }) {
            return Err(DashboardError::UnsupportedContext);
        }
        let (cols, rows) = {
            let terminal = crate::TERMINAL.lock();
            let terminal = terminal.as_ref().ok_or(DashboardError::NoTerminal)?;
            (terminal.columns(), terminal.rows())
        };
        if cols < 10 || rows < 6 || (panels.len() > 1 && (rows - 3) / panels.len().div_ceil(2) < 3)
        {
            return Err(DashboardError::TerminalTooSmall);
        }
        cursor::with_hidden_cursor(|| {
            self.clear();
            serve::Serve::render_server_dashboard(cols, rows, system_title, panels);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Context, DashboardError, ScreenData, TERMINAL, Wuu};
    use os_terminal::{Terminal, font::BitmapFont};

    #[test]
    fn auto_dashboard_uses_current_terminal_dimensions_and_clears_previous_content() {
        let _guard = crate::framebuffer::TERMINAL_TEST_LOCK.lock();
        let ui = Wuu::new(Context::Server { cols: 1, rows: 1 });
        assert_eq!(
            ui.render_dashboard_auto("Dashboard", &[]),
            Err(DashboardError::NoTerminal)
        );
        assert_eq!(
            Wuu::new(Context::Console {
                width_px: 1,
                height_px: 1
            })
            .render_dashboard_auto("Dashboard", &[]),
            Err(DashboardError::UnsupportedContext)
        );

        let mut previous_size = None;
        for (width, height) in [(240usize, 160usize), (320, 240)] {
            let mut actual = vec![0u32; width * height];
            let mut expected = vec![0u32; width * height];
            let screen = |pixels: &mut [u32]| ScreenData {
                ptr: pixels.as_mut_ptr().cast(),
                width: width as u64,
                height: height as u64,
                pitch: (width * 4) as u64,
            };
            let terminal = Terminal::new(screen(&mut actual), Box::new(BitmapFont));
            let size = (terminal.columns(), terminal.rows());
            if let Some(previous) = previous_size {
                assert_ne!(size, previous);
            }
            previous_size = Some(size);
            *TERMINAL.lock() = Some(terminal);
            crate::cursor::home();
            crate::print!("stale content");
            let panel = crate::Panel::new(
                "Panel",
                "body",
                crate::Status::Normal,
                crate::DropDownTerm::new(""),
            );
            let too_many = [panel; 64];
            assert_eq!(
                ui.render_dashboard_auto("Dashboard", &too_many),
                Err(DashboardError::TerminalTooSmall)
            );
            ui.render_dashboard_auto("Dashboard", &[]).unwrap();
            drop(TERMINAL.lock().take());

            *TERMINAL.lock() = Some(Terminal::new(screen(&mut expected), Box::new(BitmapFont)));
            crate::cursor::home();
            let reference = Wuu::new(Context::Server {
                cols: size.0,
                rows: size.1,
            });
            reference.clear();
            reference.render_dashboard("Dashboard", &[]);
            drop(TERMINAL.lock().take());
            assert_eq!(actual, expected);
        }
        let mut small = vec![0u32; 32 * 32];
        let screen = ScreenData {
            ptr: small.as_mut_ptr().cast(),
            width: 32,
            height: 32,
            pitch: 32 * 4,
        };
        *TERMINAL.lock() = Some(Terminal::new(screen, Box::new(BitmapFont)));
        assert_eq!(
            ui.render_dashboard_auto("Dashboard", &[]),
            Err(DashboardError::TerminalTooSmall)
        );
        drop(TERMINAL.lock().take());
    }
}
