use crate::framebuffer::{Rect, Viewport};
use crate::model::Direction;
use crate::prompt::PromptKey;
use os_terminal::Rgb;

/// Maximum UTF-8 byte length of the live tile filter.
pub const TILE_FILTER_CAPACITY: usize = 32;

/// A single selectable tile inside a panel's local menu.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Tile<'a> {
    /// Stable identifier (e.g. Plan ID or workspace action).
    pub id: &'a str,
    /// Human-readable label displayed on the tile.
    pub label: &'a str,
    /// Optional single-character shortcut when the filter is empty.
    pub hotkey: Option<char>,
    /// Flat accent color for the tile border/header.
    pub accent: Rgb,
}

impl<'a> Tile<'a> {
    /// Creates a new tile definition.
    #[must_use]
    pub const fn new(id: &'a str, label: &'a str, hotkey: Option<char>, accent: Rgb) -> Self {
        Self {
            id,
            label,
            hotkey,
            accent,
        }
    }
}

/// Result of feeding a key event to [`TileMenu::handle_key`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TileAction<'a> {
    /// No state change or internal navigation/filter update only.
    None,
    /// The user closed the menu (`Escape`).
    Closed,
    /// The user activated a tile (`Enter` or hotkey).
    Selected(&'a Tile<'a>),
}

/// Visual palette for rendering a [`TileMenu`] on a pure black background.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TileTheme {
    pub background: Rgb,
    pub tile_bg: Rgb,
    pub tile_selected_bg: Rgb,
    pub border: Rgb,
    pub border_selected: Rgb,
    pub filter_bar_bg: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
}
impl Default for TileTheme {
    fn default() -> Self {
        Self {
            background: (0, 0, 0),
            tile_bg: (18, 18, 18),
            tile_selected_bg: (38, 38, 38),
            border: (60, 60, 60),
            border_selected: (230, 230, 230),
            filter_bar_bg: (12, 12, 12),
            text: (235, 235, 235),
            text_muted: (140, 140, 140),
        }
    }
}

/// Per-panel local tile menu state (back facet of a panel).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TileMenu {
    is_open: bool,
    cols: usize,
    selected: usize,
    filter: [u8; TILE_FILTER_CAPACITY],
    filter_len: usize,
}

impl Default for TileMenu {
    fn default() -> Self {
        Self::new(2)
    }
}

impl TileMenu {
    /// Creates a closed tile menu with `cols` columns (clamped to at least 1).
    #[must_use]
    pub const fn new(cols: usize) -> Self {
        Self {
            is_open: false,
            cols: if cols == 0 { 1 } else { cols },
            selected: 0,
            filter: [0; TILE_FILTER_CAPACITY],
            filter_len: 0,
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn render_with_font<F>(
        &self,
        vp: &mut Viewport<'_>,
        tiles: &[Tile<'_>],
        theme: &TileTheme,
        scale: usize,
        mut glyph: F,
    ) where
        F: FnMut(char) -> [u8; 8],
    {
        let scaling = if scale == 0 { 1 } else { scale };
        let char_px = 8 * scaling;
        let (width, height) = vp.size();
        if width == 0 || height == 0 {
            return;
        }

        vp.fill_rect(Rect::new(0, 0, width, height), theme.background);

        let filter_h = if height >= char_px * 4 {
            char_px + 8
        } else {
            0
        };
        let grid_h = height.saturating_sub(filter_h);
        let gap = 6 * scaling;

        if filter_h > 0 {
            let bar = Rect::new(0, grid_h, width, filter_h);
            vp.fill_rect(bar, theme.filter_bar_bg);
            vp.draw_hline(0, grid_h, width, theme.border);

            let text_y = grid_h + 4;
            vp.draw_text_8x8_scaled(6, text_y, "> ", scaling, theme.text_muted, &mut glyph);
            let query = self.filter();
            if !query.is_empty() {
                vp.draw_text_8x8_scaled(
                    6 + char_px * 2,
                    text_y,
                    query,
                    scaling,
                    theme.text,
                    &mut glyph,
                );
            }
        }

        let query = self.filter();
        let count = self.matching_count(tiles);
        if count == 0 || grid_h <= gap * 2 || width <= gap * 2 {
            return;
        }

        let cols = self.cols;
        let rows = count.div_ceil(cols);
        let usable_w = width.saturating_sub(gap * (cols + 1));
        let usable_h = grid_h.saturating_sub(gap * (rows + 1));
        let tile_w = usable_w / cols;
        let tile_h = usable_h / rows;

        if tile_w == 0 || tile_h == 0 {
            return;
        }

        for (visible_idx, tile) in tiles
            .iter()
            .filter(|t| matches_filter(t, query))
            .enumerate()
        {
            let col = visible_idx % cols;
            let row = visible_idx / cols;
            let gap_x = gap + col * (tile_w + gap);
            let gap_y = gap + row * (tile_h + gap);
            let rect = Rect::new(gap_x, gap_y, tile_w, tile_h);
            let is_selected = visible_idx == self.selected;

            vp.fill_rect(
                rect,
                if is_selected {
                    theme.tile_selected_bg
                } else {
                    theme.tile_bg
                },
            );
            if tile_h >= 3 * scaling {
                vp.fill_rect(Rect::new(gap_x, gap_y, tile_w, 3 * scaling), tile.accent);
            }
            vp.draw_border(
                rect,
                if is_selected {
                    theme.border_selected
                } else {
                    theme.border
                },
            );

            let pad = 4 * scaling;
            if tile_w > pad * 2 && tile_h > pad * 2 + char_px {
                let mut inner = vp.sub_viewport(Rect::new(
                    gap_x + pad,
                    gap_y + pad + 2 * scaling,
                    tile_w - pad * 2,
                    tile_h - pad * 2 - 2 * scaling,
                ));
                inner.draw_text_8x8_scaled(0, 0, tile.label, scaling, theme.text, &mut glyph);

                if let Some(key) = tile.hotkey {
                    let (iw, ih) = inner.size();
                    if iw >= char_px && ih >= char_px * 2 {
                        let mut buf = [0u8; 4];
                        let txt = key.encode_utf8(&mut buf);
                        inner.draw_text_8x8_scaled(
                            iw - char_px,
                            ih - char_px,
                            txt,
                            scaling,
                            tile.accent,
                            &mut glyph,
                        );
                    }
                }
            }
        }
    }
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.is_open
    }

    /// Opens the menu and resets the filter and selection.
    pub const fn open(&mut self) {
        self.is_open = true;
        self.selected = 0;
        self.filter_len = 0;
    }

    /// Closes the menu and clears the filter.
    pub const fn close(&mut self) {
        self.is_open = false;
        self.filter_len = 0;
    }

    /// Toggles the menu open or closed.
    pub const fn toggle(&mut self) {
        if self.is_open {
            self.close();
        } else {
            self.open();
        }
    }

    /// Returns the active filter query as a UTF-8 string slice.
    #[must_use]
    pub fn filter(&self) -> &str {
        core::str::from_utf8(&self.filter[..self.filter_len]).unwrap_or("")
    }

    /// Returns the index of the selected tile among the currently matching tiles.
    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    /// Processes a [`PromptKey`] against `tiles` and returns the resulting action.
    pub fn handle_key<'a>(&mut self, key: PromptKey, tiles: &'a [Tile<'a>]) -> TileAction<'a> {
        if !self.is_open {
            return TileAction::None;
        }

        match key {
            PromptKey::Escape => {
                self.close();
                TileAction::Closed
            }
            PromptKey::Enter => {
                if let Some(tile) = self.selected_tile(tiles) {
                    self.close();
                    TileAction::Selected(tile)
                } else {
                    TileAction::None
                }
            }
            PromptKey::Left | PromptKey::Control('h') => {
                self.move_selection(Direction::Left, tiles);
                TileAction::None
            }
            PromptKey::Right | PromptKey::Control('l') => {
                self.move_selection(Direction::Right, tiles);
                TileAction::None
            }
            PromptKey::Up | PromptKey::Control('k') => {
                self.move_selection(Direction::Up, tiles);
                TileAction::None
            }
            PromptKey::Down | PromptKey::Control('j') => {
                self.move_selection(Direction::Down, tiles);
                TileAction::None
            }
            PromptKey::Backspace => {
                self.pop_filter_char();
                self.clamp_selection(tiles);
                TileAction::None
            }
            PromptKey::Alt(ch) => {
                if let Some(tile) = tiles.iter().find(|t| t.hotkey == Some(ch)) {
                    self.close();
                    TileAction::Selected(tile)
                } else {
                    TileAction::None
                }
            }
            PromptKey::Character(ch) => {
                self.push_filter_char(ch);
                self.selected = 0;
                TileAction::None
            }
            _ => TileAction::None,
        }
    }

    /// Returns the currently highlighted tile after applying the live filter.
    #[must_use]
    pub fn selected_tile<'a>(&self, tiles: &'a [Tile<'a>]) -> Option<&'a Tile<'a>> {
        let query = self.filter();
        tiles
            .iter()
            .filter(|tile| matches_filter(tile, query))
            .nth(self.selected)
    }

    /// Renders the tile sub-grid inside the panel's [`Viewport`].
    pub fn render(&self, vp: &mut Viewport<'_>, tiles: &[Tile<'_>], theme: &TileTheme) {
        let (w, h) = vp.size();
        if w == 0 || h == 0 {
            return;
        }

        // Pure black panel background
        vp.fill_rect(Rect::new(0, 0, w, h), theme.background);

        let filter_h = if h >= 32 { 16 } else { 0 };
        let grid_h = h.saturating_sub(filter_h);
        let gap = 6usize;

        if filter_h > 0 {
            let bar = Rect::new(0, grid_h, w, filter_h);
            vp.fill_rect(bar, theme.filter_bar_bg);
            vp.draw_hline(0, grid_h, w, theme.border);
        }

        let query = self.filter();
        let count = self.matching_count(tiles);
        if count == 0 || grid_h <= gap * 2 || w <= gap * 2 {
            return;
        }

        let cols = self.cols;
        let rows = count.div_ceil(cols);
        let usable_w = w.saturating_sub(gap * (cols + 1));
        let usable_h = grid_h.saturating_sub(gap * (rows + 1));
        let tile_w = usable_w / cols;
        let tile_h = usable_h / rows;

        if tile_w == 0 || tile_h == 0 {
            return;
        }

        for (visible_idx, tile) in tiles
            .iter()
            .filter(|t| matches_filter(t, query))
            .enumerate()
        {
            let col = visible_idx % cols;
            let row = visible_idx / cols;
            let x = gap + col * (tile_w + gap);
            let y = gap + row * (tile_h + gap);
            let rect = Rect::new(x, y, tile_w, tile_h);
            let is_selected = visible_idx == self.selected;

            vp.fill_rect(
                rect,
                if is_selected {
                    theme.tile_selected_bg
                } else {
                    theme.tile_bg
                },
            );
            // Top accent strip (flat W8-style visual anchor)
            if tile_h >= 4 {
                vp.fill_rect(Rect::new(x, y, tile_w, 3), tile.accent);
            }
            vp.draw_border(
                rect,
                if is_selected {
                    theme.border_selected
                } else {
                    theme.border
                },
            );
            // Hook: draw `tile.label` and `tile.hotkey` here once pixel text blitting is added.
        }
    }

    fn matching_count(&self, tiles: &[Tile<'_>]) -> usize {
        let query = self.filter();
        tiles.iter().filter(|t| matches_filter(t, query)).count()
    }

    fn clamp_selection(&mut self, tiles: &[Tile<'_>]) {
        let count = self.matching_count(tiles);
        if count == 0 {
            self.selected = 0;
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }

    fn move_selection(&mut self, dir: Direction, tiles: &[Tile<'_>]) {
        let count = self.matching_count(tiles);
        if count == 0 {
            self.selected = 0;
            return;
        }
        let col = self.selected % self.cols;
        let next = match dir {
            Direction::Left if col > 0 => self.selected - 1,
            Direction::Right if col + 1 < self.cols && self.selected + 1 < count => {
                self.selected + 1
            }
            Direction::Up if self.selected >= self.cols => self.selected - self.cols,
            Direction::Down if self.selected + self.cols < count => self.selected + self.cols,
            _ => self.selected,
        };
        self.selected = next;
    }

    fn push_filter_char(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf).as_bytes();
        if self.filter_len + encoded.len() <= TILE_FILTER_CAPACITY {
            self.filter[self.filter_len..self.filter_len + encoded.len()].copy_from_slice(encoded);
            self.filter_len += encoded.len();
        }
    }

    const fn pop_filter_char(&mut self) {
        while self.filter_len > 0 {
            self.filter_len -= 1;
            // Stop once we removed the leading UTF-8 byte.
            if (self.filter[self.filter_len] & 0b1100_0000) != 0b1000_0000 {
                break;
            }
        }
    }
}

fn matches_filter(tile: &Tile<'_>, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    contains_ascii_case_insensitive(tile.label, query)
        || contains_ascii_case_insensitive(tile.id, query)
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len()).any(|window| {
        window
            .iter()
            .zip(n.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

#[cfg(test)]
mod tests {
    use super::{Tile, TileAction, TileMenu, TileTheme};
    use crate::framebuffer::{Rect, ScreenData};
    use crate::prompt::PromptKey;

    const TILES: [Tile<'static>; 4] = [
        Tile::new("term", "Terminal", Some('t'), (80, 160, 255)),
        Tile::new("edit", "Editor", Some('e'), (120, 220, 120)),
        Tile::new("plan", "Plan Manager", Some('p'), (255, 180, 60)),
        Tile::new("zen", "Zen Mode", Some('z'), (200, 100, 255)),
    ];

    #[test]
    fn menu_navigates_filters_and_selects_tiles() {
        let mut menu = TileMenu::new(2);
        menu.open();
        assert!(menu.is_open());

        // Move right -> Editor (index 1), then down -> Zen Mode (index 3)
        menu.handle_key(PromptKey::Control('l'), &TILES);
        menu.handle_key(PromptKey::Control('j'), &TILES);
        assert_eq!(menu.selected_tile(&TILES), Some(&TILES[3]));

        // Live filter "pl" -> matches only "Plan Manager"
        menu.handle_key(PromptKey::Character('p'), &TILES);
        menu.handle_key(PromptKey::Character('l'), &TILES);
        assert_eq!(menu.filter(), "pl");
        assert_eq!(menu.selected_tile(&TILES), Some(&TILES[2]));

        // Enter selects and closes
        assert_eq!(
            menu.handle_key(PromptKey::Enter, &TILES),
            TileAction::Selected(&TILES[2])
        );
        assert!(!menu.is_open());
    }

    #[test]
    fn menu_renders_clipped_inside_panel_viewport() {
        let mut pixels = vec![0u32; 120 * 80];
        let mut screen = unsafe {
            ScreenData::from_raw_parts(pixels.as_mut_ptr().cast(), pixels.len() * 4, 120, 80, 480)
                .unwrap()
        };
        let mut menu = TileMenu::new(2);
        menu.open();

        let mut vp = screen.viewport(Rect::new(10, 10, 100, 60));
        menu.render(&mut vp, &TILES, &TileTheme::default());

        // Pixel outside the panel viewport must stay untouched
        assert_eq!(pixels[0], 0);
    }
}
