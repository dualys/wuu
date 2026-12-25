//! Allocation-free terminal UI helpers for `no_std` applications.
//!
//! Wuu provides status messages, tables, trees, progress indicators, logs,
//! event-driven prompts and a framebuffer dashboard. Formatting APIs accept
//! any [`core::fmt::Write`] destination, so they can be used without a
//! configured terminal:
//!
//! ```
//! use wuu::{MessageLevel, write_message};
//!
//! let mut output = String::new();
//! write_message(&mut output, MessageLevel::Info, "Ready").unwrap();
//! assert_eq!(output, "[INFO] Ready\n");
//! ```
//!
//! Printing helpers instead write to [`TERMINAL`]; the host must initialize
//! it with an `os-terminal` instance. Without one, they produce no output.
//! The host also owns input, timing, terminal resize events and framebuffer
//! memory. The optional `linux-keyboard` feature provides a Linux raw-mode
//! input adapter and uses `std`.

#![allow(clippy::cargo)]
#![cfg_attr(not(any(test, feature = "linux-keyboard")), no_std)]

/// Character-cell drawing traits and border glyphs.
pub mod drawing;
/// Framebuffer integration, the shared terminal and output macros.
pub mod framebuffer;
/// Dashboard contexts, panels and their state.
pub mod model;
/// Determinate progress bars.
pub mod progress;
/// Event-driven activity spinners.
pub mod spinner;
/// Fixed-capacity UTF-8 formatting buffers.
pub mod stack_string;
/// Colors, color modes and reusable themes.
pub mod style;

/// Declarative command-line argument parsing.
pub mod console;
/// Cursor positioning, visibility and screen clearing.
pub mod cursor;
/// Unified-diff rendering and highlighting.
pub mod diff;
/// Keyboard decoding and the optional Linux input adapter.
pub mod keyboard;
/// Severity-filtered logging.
pub mod log;
/// Labeled messages, status lines and formatting macros.
pub mod message;
/// Event-driven interactive prompts.
pub mod prompt;
/// Character-cell server dashboard renderer.
pub mod serve;
/// Borrowed tables and border styles.
pub mod table;
mod text;
/// Per-panel local tile menu and renderer.
pub mod tile_menu;
/// Borrowed tree nodes and tree rendering.
pub mod tree;

pub use console::{Arg, Command, Console, MAX_CONSOLE_ARGS, ParseError};
pub use diff::Diff;
pub use drawing::{
    BOTTOM_LEFT_CORNER, BOTTOM_RIGHT_CORNER, DisplayMode, Draw, HORIZONTAL_LINE, LEFT_SPLITTER,
    POINT_CHAR, RIGHT_SPLITTER, TOP_LEFT_CORNER, TOP_RIGHT_CORNER, VERTICAL_LINE,
};
pub use framebuffer::TERMINAL;
pub use framebuffer::{FramebufferError, Rect, ScreenData, Viewport};
pub use keyboard::{ASCII_KEY_TABLE, AsciiKeyDecoder};
pub use log::{LogLevel, Logger};
pub use message::{
    MessageLevel, ko, ko_custom, ok, ok_custom, print_message, print_styled_message, write_ko,
    write_ko_custom, write_message, write_ok, write_ok_custom, write_styled_message,
    write_themed_message,
};
pub use model::{Context, Direction, DropDownTerm, Grid, Panel, Status};
pub use noun::Noun;
pub use progress::ProgressBar;
pub use prompt::{Prompt, PromptError, PromptKey, PromptResult, PromptState, TEXT_CAPACITY};
pub use spinner::{EmptySpinnerFrames, Spinner};
pub use stack_string::StackString;
pub use style::{Color, ColorMode, Theme};
pub use table::{Table, TableStyle};
pub use tile_menu::{TILE_FILTER_CAPACITY, Tile, TileAction, TileMenu, TileTheme};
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
    /// Renders a 2x2 [`Grid`] of panels directly into a pixel [`ScreenData`] framebuffer.
    ///
    /// For each visible panel:
    /// - if its [`TileMenu`] is open, renders the local tile sub-grid inside its clipped viewport;
    /// - otherwise, clears its area and calls `draw_panel` with a clipped [`Viewport`] and focus state.
    #[allow(clippy::too_many_arguments)]
    pub fn render_grid<F>(
        &self,
        screen: &mut ScreenData,
        grid: &Grid,
        menus: &[TileMenu; 4],
        tiles: &[Tile<'_>],
        theme: &TileTheme,
        gap: usize,
        mut draw_panel: F,
    ) where
        F: FnMut(usize, &mut framebuffer::Viewport<'_>, bool),
    {
        let area = screen.rect();
        // Fond noir pur sur tout l'écran (couvre aussi les gaps entre panels)
        screen.full_viewport().fill_rect(area, theme.background);

        for (panel_id, _) in menus.iter().enumerate().take(4) {
            let Some(rect) = grid.panel_rect(panel_id, area, gap) else {
                continue;
            };
            let is_focused = grid.focused() == panel_id;
            let mut vp = screen.viewport(rect);

            if menus[panel_id].is_open() {
                menus[panel_id].render(&mut vp, tiles, theme);
            } else {
                let (w, h) = vp.size();
                vp.fill_rect(Rect::new(0, 0, w, h), theme.background);
                draw_panel(panel_id, &mut vp, is_focused);
            }

            // Bordure de cadre du panel (contraste net sur le panel actif)
            let (w, h) = vp.size();
            let border_color = if is_focused {
                theme.border_selected
            } else {
                theme.border
            };
            vp.draw_border(Rect::new(0, 0, w, h), border_color);
        }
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
    /// The terminal must be at least 10 columns by 6 rows and tall enough
    /// to fit every requested panel. On failure, the screen is not cleared.
    ///
    /// # Errors
    ///
    /// Returns [`DashboardError`] if the context is not a server context, no
    /// terminal is configured, or the terminal is too small.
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
    use crate::{Grid, Tile, TileMenu, TileTheme};

    use super::{Context, DashboardError, ScreenData, TERMINAL, Wuu};
    use os_terminal::{Terminal, font::BitmapFont};

    #[test]
    fn render_grid_draws_four_panels_and_active_tile_menu() {
        let mut pixels = vec![0u32; 100 * 100];
        let mut screen = unsafe {
            ScreenData::from_raw_parts(pixels.as_mut_ptr().cast(), pixels.len() * 4, 100, 100, 400)
                .unwrap()
        };

        let ui = Wuu::new(Context::Console {
            width_px: 100,
            height_px: 100,
        });
        let grid = Grid::new();
        let mut menus = [TileMenu::new(2); 4];
        menus[0].open();

        let tiles = [
            Tile::new("term", "Terminal", Some('t'), (80, 160, 255)),
            Tile::new("edit", "Editor", Some('e'), (120, 220, 120)),
        ];
        let theme = TileTheme::default();
        let mut drawn_panels = [false; 4];

        ui.render_grid(
            &mut screen,
            &grid,
            &menus,
            &tiles,
            &theme,
            2,
            |id, _vp, _focused| {
                drawn_panels[id] = true;
            },
        );

        // Le panel 0 affiche son TileMenu (pas le callback contenu), les 3 autres affichent leur contenu
        assert_eq!(drawn_panels, [false, true, true, true]);
        // Le coin (0, 0) doit porter la bordure du panel actif
        let expected_border = ((theme.border_selected.0 as u32) << 16)
            | ((theme.border_selected.1 as u32) << 8)
            | (theme.border_selected.2 as u32);
        assert_eq!(pixels[0], expected_border);
    }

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
            let screen = |pixels: &mut [u32]| {
                // SAFETY: Each buffer is exclusively held until its terminal
                // is removed and dropped, before the buffer is read again.
                unsafe {
                    ScreenData::from_raw_parts(
                        pixels.as_mut_ptr().cast(),
                        pixels.len() * 4,
                        width,
                        height,
                        width * 4,
                    )
                }
                .unwrap()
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
        // SAFETY: The buffer remains alive and exclusively owned until the
        // terminal is removed and dropped below.
        let screen = unsafe {
            ScreenData::from_raw_parts(small.as_mut_ptr().cast(), small.len() * 4, 32, 32, 32 * 4)
        }
        .unwrap();
        *TERMINAL.lock() = Some(Terminal::new(screen, Box::new(BitmapFont)));
        assert_eq!(
            ui.render_dashboard_auto("Dashboard", &[]),
            Err(DashboardError::TerminalTooSmall)
        );
        drop(TERMINAL.lock().take());
    }
}
