use crate::framebuffer::Rect;

/// Cardinal navigation and fusion direction (`h`, `l`, `k`, `j`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Left (`h`).
    Left,
    /// Right (`l`).
    Right,
    /// Up (`k`).
    Up,
    /// Down (`j`).
    Down,
}

/// Fixed 2x2 panel grid supporting directional focus, fusion, and Zen mode.
///
/// Cell indices follow row-major order:
/// - `0`: top-left
/// - `1`: top-right
/// - `2`: bottom-left
/// - `3`: bottom-right
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    /// Which panel ID (`0..4`) currently owns each of the 4 grid cells.
    owners: [usize; 4],
    /// Currently focused panel ID (`0..4`).
    focused: usize,
    /// When `true`, only the focused panel is projected fullscreen while
    /// preserving the underlying grid for phantom navigation.
    zen: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    /// Creates a standard 2x2 grid with focus on the top-left panel (`0`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            owners: [0, 1, 2, 3],
            focused: 0,
            zen: false,
        }
    }

    /// Returns the currently focused panel ID (`0..4`).
    #[must_use]
    pub const fn focused(&self) -> usize {
        self.focused
    }

    /// Returns whether Zen mode is active.
    #[must_use]
    pub const fn is_zen(&self) -> bool {
        self.zen
    }

    /// Toggles Zen mode without altering the underlying fusion layout.
    pub const fn toggle_zen(&mut self) {
        self.zen = !self.zen;
    }

    /// Restores the default 2x2 grid (unmerges all panels) and keeps focus valid.
    pub const fn reset_fusion(&mut self) {
        self.owners = [0, 1, 2, 3];
    }

    /// Returns whether `panel_id` currently owns at least one cell in the grid.
    #[must_use]
    pub fn is_visible(&self, panel_id: usize) -> bool {
        if self.zen {
            return panel_id == self.focused;
        }
        self.owners.contains(&panel_id)
    }

    /// Moves focus to the neighboring panel in `dir`.
    ///
    /// Returns `true` if focus changed. Works in Zen mode too ("phantom grid").
    pub fn focus(&mut self, dir: Direction) -> bool {
        let Some((min_c, max_c, min_r, max_r)) = self.cell_bounds(self.focused) else {
            return false;
        };

        let target_cell = match dir {
            Direction::Left if min_c > 0 => (min_c - 1, min_r),
            Direction::Right if max_c < 1 => (max_c + 1, min_r),
            Direction::Up if min_r > 0 => (min_c, min_r - 1),
            Direction::Down if max_r < 1 => (min_c, max_r + 1),
            _ => return false,
        };

        let next = self.owners[cell_index(target_cell.0, target_cell.1)];
        if next == self.focused {
            false
        } else {
            self.focused = next;
            true
        }
    }

    /// Merges the focused panel into its neighbor(s) in `dir`, absorbing their space.
    ///
    /// Returns `true` if the grid geometry changed.
    pub fn fuse(&mut self, dir: Direction) -> bool {
        let Some((min_c, max_c, min_r, max_r)) = self.cell_bounds(self.focused) else {
            return false;
        };

        let mut changed = false;
        match dir {
            Direction::Left if min_c > 0 => {
                for r in min_r..=max_r {
                    self.owners[cell_index(min_c - 1, r)] = self.focused;
                }
                changed = true;
            }
            Direction::Right if max_c < 1 => {
                for r in min_r..=max_r {
                    self.owners[cell_index(max_c + 1, r)] = self.focused;
                }
                changed = true;
            }
            Direction::Up if min_r > 0 => {
                for c in min_c..=max_c {
                    self.owners[cell_index(c, min_r - 1)] = self.focused;
                }
                changed = true;
            }
            Direction::Down if max_r < 1 => {
                for c in min_c..=max_c {
                    self.owners[cell_index(c, max_r + 1)] = self.focused;
                }
                changed = true;
            }
            _ => {}
        }
        changed
    }

    /// Computes the pixel [`Rect`] for `panel_id` inside `area` with `gap` pixels
    /// between adjacent panels. Returns `None` if the panel is absorbed or hidden by Zen.
    #[must_use]
    pub fn panel_rect(&self, panel_id: usize, area: Rect, gap: usize) -> Option<Rect> {
        if area.is_empty() || panel_id >= 4 {
            return None;
        }
        if self.zen {
            return (panel_id == self.focused).then_some(area);
        }

        let (min_c, max_c, min_r, max_r) = self.cell_bounds(panel_id)?;

        let half_w = area.width.saturating_sub(gap) / 2;
        let right_x = area.x + half_w + gap;
        let right_w = area.right().saturating_sub(right_x);

        let half_h = area.height.saturating_sub(gap) / 2;
        let bottom_y = area.y + half_h + gap;
        let bottom_h = area.bottom().saturating_sub(bottom_y);

        let (x, width) = match (min_c, max_c) {
            (0, 0) => (area.x, half_w),
            (1, 1) => (right_x, right_w),
            _ => (area.x, area.width),
        };

        let (y, height) = match (min_r, max_r) {
            (0, 0) => (area.y, half_h),
            (1, 1) => (bottom_y, bottom_h),
            _ => (area.y, area.height),
        };

        Some(Rect::new(x, y, width, height))
    }

    fn cell_bounds(&self, panel_id: usize) -> Option<(usize, usize, usize, usize)> {
        let mut min_c = usize::MAX;
        let mut max_c = 0;
        let mut min_r = usize::MAX;
        let mut max_r = 0;
        let mut found = false;

        for (idx, _) in self.owners.iter().enumerate() {
            if self.owners[idx] == panel_id {
                let c = idx % 2;
                let r = idx / 2;
                if c < min_c {
                    min_c = c;
                }
                if c > max_c {
                    max_c = c;
                }
                if r < min_r {
                    min_r = r;
                }
                if r > max_r {
                    max_r = r;
                }
                found = true;
            }
        }

        found.then_some((min_c, max_c, min_r, max_r))
    }
}

#[inline]
const fn cell_index(col: usize, row: usize) -> usize {
    row * 2 + col
}

/// State and text for a window's contextual drop-down terminal.
#[derive(Copy, Clone)]
pub struct DropDownTerm<'a> {
    /// Whether the terminal drawer is open.
    pub is_open: bool,
    /// Context-specific prompt, such as a location or file name.
    pub prompt: &'a str,
    /// Command history or output for this window.
    pub output: &'a str,
    /// Command currently being entered.
    pub input: &'a str,
}

impl<'a> DropDownTerm<'a> {
    /// Creates a closed terminal drawer associated with the given prompt.
    #[must_use]
    pub const fn new(prompt: &'a str) -> Self {
        Self {
            is_open: false,
            prompt,
            output: "",
            input: "",
        }
    }

    /// Creates an open terminal drawer with the given output and current input.
    #[must_use]
    pub const fn open_with(prompt: &'a str, output: &'a str, input: &'a str) -> Self {
        Self {
            is_open: true,
            prompt,
            output,
            input,
        }
    }

    /// Toggles whether the terminal drawer is open.
    pub const fn toggle(&mut self) {
        self.is_open = !self.is_open;
    }
}

/// Display environment and its dimensions.
#[derive(Copy, Clone)]
pub enum Context {
    /// Character-cell display, measured in columns and rows.
    Server {
        /// Display width in character columns.
        cols: usize,
        /// Display height in character rows.
        rows: usize,
    },
    /// Pixel-based console display.
    Console {
        /// Display width in pixels.
        width_px: usize,
        /// Display height in pixels.
        height_px: usize,
    },
    /// Pixel-based watch display, described by its pixel size.
    Watch {
        /// Display size in pixels.
        size_px: usize,
    },
}

/// Semantic panel state used to determine its visual style.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Status {
    /// Default panel appearance.
    Normal,
    /// Panel currently has focus.
    Focused,
    /// Panel is displaying an alert.
    Alert,
}

/// A logical window with content and an associated drop-down terminal.
#[derive(Copy, Clone)]
pub struct Panel<'a> {
    /// Panel title.
    pub title: &'a str,
    /// Panel body text.
    pub content: &'a str,
    /// Semantic state that controls the panel's visual style.
    pub status: Status,
    /// Contextual terminal state associated with this panel.
    pub term: DropDownTerm<'a>,
}

impl<'a> Panel<'a> {
    /// Creates a panel with its title, content, status, and terminal state.
    #[must_use]
    pub const fn new(
        title: &'a str,
        content: &'a str,
        status: Status,
        term: DropDownTerm<'a>,
    ) -> Self {
        Self {
            title,
            content,
            status,
            term,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Direction, DropDownTerm, Grid, Panel, Status};
    use crate::framebuffer::Rect;
    #[test]
    fn grid_focus_and_fusion_preserve_rectangles() {
        let mut grid = Grid::new();
        let screen = Rect::new(0, 0, 100, 100);

        // Navigation 2x2
        assert_eq!(grid.focused(), 0);
        assert!(grid.focus(Direction::Right));
        assert_eq!(grid.focused(), 1);
        assert!(grid.focus(Direction::Down));
        assert_eq!(grid.focused(), 3);
        assert!(!grid.focus(Direction::Right));

        // Fusion du panel 3 vers la gauche : il absorbe le panel 2 (moitié basse)
        assert!(grid.fuse(Direction::Left));
        assert!(!grid.is_visible(2));
        assert_eq!(
            grid.panel_rect(3, screen, 0),
            Some(Rect::new(0, 50, 100, 50))
        );
        assert_eq!(grid.panel_rect(0, screen, 0), Some(Rect::new(0, 0, 50, 50)));

        // Fusion vers le haut : le panel 3 absorbe tout l'écran
        assert!(grid.fuse(Direction::Up));
        assert_eq!(grid.panel_rect(3, screen, 0), Some(screen));
        assert!(!grid.is_visible(0));
        assert!(!grid.is_visible(1));

        // Réinitialisation de la grille
        grid.reset_fusion();
        assert!(grid.is_visible(0));
        assert_eq!(grid.panel_rect(0, screen, 4), Some(Rect::new(0, 0, 48, 48)));
    }

    #[test]
    fn grid_zen_mode_isolates_focused_panel_with_phantom_navigation() {
        let mut grid = Grid::new();
        let screen = Rect::new(0, 0, 200, 100);

        grid.toggle_zen();
        assert!(grid.is_zen());
        assert_eq!(grid.panel_rect(0, screen, 4), Some(screen));
        assert_eq!(grid.panel_rect(1, screen, 4), None);

        // Navigation fantôme en mode Zen
        assert!(grid.focus(Direction::Right));
        assert_eq!(grid.focused(), 1);
        assert_eq!(grid.panel_rect(1, screen, 4), Some(screen));
        assert_eq!(grid.panel_rect(0, screen, 4), None);
    }
    #[test]
    fn terminal_starts_closed_and_toggle_changes_state() {
        let mut terminal = DropDownTerm::new("src");

        assert!(!terminal.is_open);
        assert_eq!(terminal.prompt, "src");
        assert_eq!(terminal.output, "");
        assert_eq!(terminal.input, "");

        terminal.toggle();
        assert!(terminal.is_open);
        terminal.toggle();
        assert!(!terminal.is_open);
    }

    #[test]
    fn open_terminal_preserves_output_and_input() {
        let terminal = DropDownTerm::open_with("repo", "ready", "status");

        assert!(terminal.is_open);
        assert_eq!(terminal.prompt, "repo");
        assert_eq!(terminal.output, "ready");
        assert_eq!(terminal.input, "status");
    }

    #[test]
    fn panel_constructor_preserves_all_fields() {
        let terminal = DropDownTerm::new("repo");
        let panel = Panel::new("Git", "clean", Status::Focused, terminal);

        assert_eq!(panel.title, "Git");
        assert_eq!(panel.content, "clean");
        assert!(matches!(panel.status, Status::Focused));
        assert!(!panel.term.is_open);
    }
}
