use core::fmt::{self, Write};

use os_terminal::{DrawTarget, Rgb, Terminal};
use spin::Mutex;

// SAFETY: L'accès concurrent au framebuffer est synchronisé par l'appelant.
unsafe impl Sync for ScreenData {}
/// A pixel-space rectangle with top-left origin `(x, y)`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// Left edge in pixels.
    pub x: usize,
    /// Top edge in pixels.
    pub y: usize,
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
}

impl Rect {
    /// Creates a new rectangle.
    #[must_use]
    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Returns whether the rectangle has zero area.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Returns the exclusive right edge, saturating on overflow.
    #[must_use]
    pub const fn right(self) -> usize {
        self.x.saturating_add(self.width)
    }

    /// Returns the exclusive bottom edge, saturating on overflow.
    #[must_use]
    pub const fn bottom(self) -> usize {
        self.y.saturating_add(self.height)
    }

    /// Returns whether `(x, y)` lies strictly inside this rectangle.
    #[must_use]
    pub const fn contains(self, x: usize, y: usize) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Returns the overlapping region between two rectangles, or an empty rect.
    #[must_use]
    pub const fn intersect(self, other: Self) -> Self {
        let left = if self.x > other.x { self.x } else { other.x };
        let top = if self.y > other.y { self.y } else { other.y };
        let r1 = self.right();
        let r2 = other.right();
        let right = if r1 < r2 { r1 } else { r2 };
        let b1 = self.bottom();
        let b2 = other.bottom();
        let bottom = if b1 < b2 { b1 } else { b2 };

        if right <= left || bottom <= top {
            Self::new(0, 0, 0, 0)
        } else {
            Self::new(left, top, right - left, bottom - top)
        }
    }
}

/// A clipped, locally-addressed view into a [`ScreenData`] framebuffer.
///
/// All drawing coordinates are relative to `(0, 0)` of this viewport and
/// silently clipped to its bounds so a panel can never overwrite its neighbors.
pub struct Viewport<'a> {
    screen: &'a mut ScreenData,
    bounds: Rect,
}
impl Viewport<'_> {
    /// Returns the clipped `(width, height)` of this viewport in pixels.
    #[must_use]
    pub const fn size(&self) -> (usize, usize) {
        (self.bounds.width, self.bounds.height)
    }
    /// Copies the portion of a full-screen `0x00RRGGBB` buffer matching this viewport's bounds.
    pub fn blit_screen_slice(&mut self, full_bg: &[u32], bg_w: usize, bg_h: usize) {
        let dst_w = self.bounds.width;
        let dst_h = self.bounds.height;
        if dst_w == 0 || dst_h == 0 || bg_w == 0 || bg_h == 0 {
            return;
        }
        if full_bg.len() < bg_w.saturating_mul(bg_h) {
            return;
        }

        let max_y = dst_h.min(bg_h.saturating_sub(self.bounds.y));
        let max_x = dst_w.min(bg_w.saturating_sub(self.bounds.x));

        for dy in 0..max_y {
            let src_row = (self.bounds.y + dy) * bg_w + self.bounds.x;
            let dst_offset = (self.bounds.y + dy) * self.screen.pitch + self.bounds.x * 4;

            // SAFETY: `self.bounds` is clamped to `ScreenData` dimensions at construction,
            // and `max_x` / `max_y` clamp reads inside `full_bg`.
            unsafe {
                let mut ptr = self.screen.ptr.add(dst_offset).cast::<u32>();
                for dx in 0..max_x {
                    ptr.write_volatile(full_bg[src_row + dx]);
                    ptr = ptr.add(1);
                }
            }
        }
    }
    /// Blits a raw `0x00RRGGBB` image slice scaled to fill the entire viewport.
    pub fn blit_scaled(&mut self, src: &[u32], src_w: usize, src_h: usize) {
        let dst_w = self.bounds.width;
        let dst_h = self.bounds.height;
        if dst_w == 0 || dst_h == 0 || src_w == 0 || src_h == 0 {
            return;
        }
        if src.len() < src_w.saturating_mul(src_h) {
            return;
        }

        for dy in 0..dst_h {
            let sy = dy.saturating_mul(src_h) / dst_h;
            let src_row = sy * src_w;
            let dst_offset = (self.bounds.y + dy) * self.screen.pitch + self.bounds.x * 4;

            // SAFETY: `self.bounds` is clamped to `ScreenData` dimensions at construction.
            unsafe {
                let mut ptr = self.screen.ptr.add(dst_offset).cast::<u32>();
                for dx in 0..dst_w {
                    let sx = dx.saturating_mul(src_w) / dst_w;
                    ptr.write_volatile(src[src_row + sx]);
                    ptr = ptr.add(1);
                }
            }
        }
    }
    /// Draws an 8x8 monochrome glyph scaled by an integer factor (`>= 1`).
    pub fn draw_glyph_8x8_scaled(
        &mut self,
        x: usize,
        y: usize,
        rows: [u8; 8],
        scale: usize,
        fg: Rgb,
    ) {
        let s = if scale == 0 { 1 } else { scale };
        for (row_idx, bits) in rows.iter().copied().enumerate() {
            if bits == 0 {
                continue;
            }
            let py = y.saturating_add(row_idx.saturating_mul(s));
            if py >= self.bounds.height {
                break;
            }
            for col_idx in 0..8usize {
                if (bits >> col_idx) & 1 != 0 {
                    let px = x.saturating_add(col_idx.saturating_mul(s));
                    self.fill_rect(Rect::new(px, py, s, s), fg);
                }
            }
        }
    }

    /// Draws a single line of 8x8 text scaled by `scale` (`>= 1`), clipped to the viewport.
    pub fn draw_text_8x8_scaled<F>(
        &mut self,
        x: usize,
        y: usize,
        text: &str,
        scale: usize,
        fg: Rgb,
        mut glyph: F,
    ) where
        F: FnMut(char) -> [u8; 8],
    {
        let s = if scale == 0 { 1 } else { scale };
        let step = 8usize.saturating_mul(s);
        let mut cursor_x = x;
        for ch in text.chars() {
            if cursor_x >= self.bounds.width {
                break;
            }
            self.draw_glyph_8x8_scaled(cursor_x, y, glyph(ch), s, fg);
            cursor_x = cursor_x.saturating_add(step);
        }
    }
    /// Draws an 8x8 monochrome glyph at local `(x, y)` using LSB-left bit order.
    pub fn draw_glyph_8x8(&mut self, x: usize, y: usize, rows: [u8; 8], fg: Rgb) {
        for (row_idx, bits) in rows.iter().copied().enumerate() {
            if bits == 0 {
                continue;
            }
            let py = y.saturating_add(row_idx);
            if py >= self.bounds.height {
                break;
            }
            for col_idx in 0..8 {
                if (bits >> col_idx) & 1 != 0 {
                    self.put_pixel(x.saturating_add(col_idx), py, fg);
                }
            }
        }
    }

    /// Draws a single line of 8x8 text at local `(x, y)`, clipped to the viewport.
    pub fn draw_text_8x8<F>(&mut self, x: usize, y: usize, text: &str, fg: Rgb, mut glyph: F)
    where
        F: FnMut(char) -> [u8; 8],
    {
        let mut cursor_x = x;
        for ch in text.chars() {
            if cursor_x >= self.bounds.width {
                break;
            }
            self.draw_glyph_8x8(cursor_x, y, glyph(ch), fg);
            cursor_x = cursor_x.saturating_add(8);
        }
    }

    /// Returns the absolute screen bounds of this viewport.
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Creates a nested viewport from coordinates relative to `self`.
    #[must_use]
    pub const fn sub_viewport(&mut self, local: Rect) -> Viewport<'_> {
        let abs = Rect::new(
            self.bounds.x.saturating_add(local.x),
            self.bounds.y.saturating_add(local.y),
            local.width,
            local.height,
        );
        Viewport {
            bounds: self.bounds.intersect(abs),
            screen: self.screen,
        }
    }

    /// Draws a single pixel in local coordinates, ignoring out-of-bounds points.
    #[inline]
    pub fn put_pixel(&mut self, x: usize, y: usize, color: Rgb) {
        if x >= self.bounds.width || y >= self.bounds.height {
            return;
        }
        let abs_x = self.bounds.x + x;
        let abs_y = self.bounds.y + y;
        self.screen.write_pixel_unchecked(abs_x, abs_y, color);
    }

    /// Fills a local rectangle with a solid color, clipped to the viewport.
    pub fn fill_rect(&mut self, rect: Rect, color: Rgb) {
        let local_clip = Rect::new(0, 0, self.bounds.width, self.bounds.height).intersect(rect);
        if local_clip.is_empty() {
            return;
        }
        let raw = encode_rgb(color);
        let start_x = self.bounds.x + local_clip.x;
        let start_y = self.bounds.y + local_clip.y;

        for row in 0..local_clip.height {
            let row_offset = (start_y + row) * self.screen.pitch + start_x * 4;
            // SAFETY: `self.bounds` is clamped to `ScreenData` dimensions at
            // construction, and `local_clip` is intersected with `self.bounds`.
            unsafe {
                let mut ptr = self.screen.ptr.add(row_offset).cast::<u32>();
                for _ in 0..local_clip.width {
                    ptr.write_volatile(raw);
                    ptr = ptr.add(1);
                }
            }
        }
    }

    /// Draws a horizontal line of `len` pixels starting at `(x, y)`.
    pub fn draw_hline(&mut self, x: usize, y: usize, len: usize, color: Rgb) {
        self.fill_rect(Rect::new(x, y, len, 1), color);
    }

    /// Draws a vertical line of `len` pixels starting at `(x, y)`.
    pub fn draw_vline(&mut self, x: usize, y: usize, len: usize, color: Rgb) {
        self.fill_rect(Rect::new(x, y, 1, len), color);
    }

    /// Draws a 1-pixel border around a local rectangle.
    pub fn draw_border(&mut self, rect: Rect, color: Rgb) {
        if rect.is_empty() {
            return;
        }
        self.draw_hline(rect.x, rect.y, rect.width, color);
        if rect.height > 1 {
            self.draw_hline(rect.x, rect.bottom() - 1, rect.width, color);
        }
        self.draw_vline(rect.x, rect.y, rect.height, color);
        if rect.width > 1 {
            self.draw_vline(rect.right() - 1, rect.y, rect.height, color);
        }
    }
}

#[inline]
const fn encode_rgb(color: Rgb) -> u32 {
    ((color.0 as u32) << 16) | ((color.1 as u32) << 8) | (color.2 as u32)
}

/// A validated, exclusively owned 32-bit framebuffer.
///
/// Use [`ScreenData::from_pixels`] for a static Rust buffer or
/// [`ScreenData::from_raw_parts`] for an OS-provided framebuffer.
pub struct ScreenData {
    ptr: *mut u8,
    width: usize,
    height: usize,
    pitch: usize,
}

/// Invalid framebuffer layout or buffer address.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FramebufferError {
    /// The framebuffer pointer is null.
    NullPointer,
    /// The framebuffer pointer is not aligned for a `u32`.
    UnalignedPointer,
    /// Width and height must both be nonzero.
    InvalidDimensions,
    /// The pitch must be a multiple of four and fit a complete pixel row.
    InvalidPitch,
    /// The layout exceeds the addressable size of a single allocation.
    LayoutOverflow,
    /// The supplied buffer is too short for the declared layout.
    BufferTooSmall,
}

// SAFETY: ScreenData ne détient qu'un pointeur brut vers le framebuffer géré exclusivement par l'hôte.
// SAFETY: L'accès concurrent au framebuffer est synchronisé par l'appelant.
impl ScreenData {
    /// Creates a framebuffer from an exclusively borrowed static pixel buffer.
    ///
    /// `pitch` is the row stride in bytes; each pixel occupies four bytes.
    /// The buffer stays borrowed for the lifetime of the program.
    ///
    /// # Errors
    ///
    /// Returns [`FramebufferError`] if the dimensions, pitch or buffer
    /// length cannot represent the requested framebuffer.
    pub fn from_pixels(
        pixels: &'static mut [u32],
        width: usize,
        height: usize,
        pitch: usize,
    ) -> Result<Self, FramebufferError> {
        let len = pixels
            .len()
            .checked_mul(4)
            .ok_or(FramebufferError::LayoutOverflow)?;
        Self::validate(pixels.as_mut_ptr().cast(), len, width, height, pitch)
    }
    /// Returns the full screen rectangle.
    #[must_use]
    pub const fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Creates a clipped [`Viewport`] over `area`.
    #[must_use]
    pub const fn viewport(&mut self, area: Rect) -> Viewport<'_> {
        let bounds = self.rect().intersect(area);
        Viewport {
            screen: self,
            bounds,
        }
    }

    /// Creates a [`Viewport`] covering the entire framebuffer.
    #[must_use]
    pub const fn full_viewport(&mut self) -> Viewport<'_> {
        let bounds = self.rect();
        Viewport {
            screen: self,
            bounds,
        }
    }

    #[inline]
    fn write_pixel_unchecked(&mut self, x: usize, y: usize, color: Rgb) {
        let offset = (y * self.pitch) + (x * 4);
        // SAFETY: Caller guarantees `x < self.width` and `y < self.height`.
        unsafe {
            self.ptr
                .add(offset)
                .cast::<u32>()
                .write_volatile(encode_rgb(color));
        }
    }
    /// Creates a framebuffer from an OS-provided memory region.
    ///
    /// `len` and `pitch` are measured in bytes. Layout and address alignment
    /// are checked, but the validity and ownership of the memory cannot be.
    ///
    /// # Safety
    ///
    /// If this returns `Ok`, `ptr` must point to a single writable allocation
    /// or framebuffer mapping of at least `len` bytes, valid until the returned
    /// value and any terminal containing it are dropped. The caller must
    /// guarantee exclusive access to that memory during this time and that it
    /// can safely be accessed from any thread. It must not be unmapped or freed.
    ///
    /// # Errors
    ///
    /// Returns [`FramebufferError`] if the address or layout is invalid.
    pub unsafe fn from_raw_parts(
        ptr: *mut u8,
        len: usize,
        width: usize,
        height: usize,
        pitch: usize,
    ) -> Result<Self, FramebufferError> {
        Self::validate(ptr, len, width, height, pitch)
    }

    fn validate(
        ptr: *mut u8,
        len: usize,
        width: usize,
        height: usize,
        pitch: usize,
    ) -> Result<Self, FramebufferError> {
        if ptr.is_null() {
            return Err(FramebufferError::NullPointer);
        }
        if !(ptr as usize).is_multiple_of(core::mem::align_of::<u32>()) {
            return Err(FramebufferError::UnalignedPointer);
        }
        if width == 0 || height == 0 {
            return Err(FramebufferError::InvalidDimensions);
        }
        let row_bytes = width
            .checked_mul(4)
            .ok_or(FramebufferError::LayoutOverflow)?;
        if !pitch.is_multiple_of(4) || pitch < row_bytes {
            return Err(FramebufferError::InvalidPitch);
        }
        let required = (height - 1)
            .checked_mul(pitch)
            .and_then(|offset| offset.checked_add(row_bytes))
            .filter(|&size| size <= isize::MAX as usize)
            .ok_or(FramebufferError::LayoutOverflow)?;
        if len < required {
            return Err(FramebufferError::BufferTooSmall);
        }
        Ok(Self {
            ptr,
            width,
            height,
            pitch,
        })
    }
}

// SAFETY: Safe construction takes an exclusive static `u32` slice; the raw
// constructor requires the caller to guarantee exclusive, thread-safe access.
unsafe impl Send for ScreenData {}

impl DrawTarget for ScreenData {
    fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    #[inline]
    fn draw_pixel(&mut self, x: usize, y: usize, color: Rgb) {
        assert!(
            x < self.width && y < self.height,
            "framebuffer pixel out of bounds"
        );
        let offset = (y * self.pitch) + (x * 4);
        // SAFETY: Construction validates alignment and the layout, and
        // bounds above ensure the pixel is inside the exclusively owned buffer.
        unsafe {
            let pixel_ptr = self.ptr.wrapping_add(offset).cast::<u32>();
            let raw_color =
                (u32::from(color.0) << 16) | (u32::from(color.1) << 8) | u32::from(color.2);
            pixel_ptr.write_volatile(raw_color);
        }
    }
}

/// Shared terminal instance used by the output macros.
///
/// Set this to `Some(terminal)` before using [`print!`] or [`println!`].
pub static TERMINAL: Mutex<Option<Terminal<ScreenData>>> = Mutex::new(None);

#[cfg(test)]
pub(crate) static TERMINAL_TEST_LOCK: Mutex<()> = Mutex::new(());

/// Adapts line feeds to the configured terminal's carriage-return behavior.
#[doc(hidden)]
pub struct TerminalWriter<'a, W: Write> {
    output: &'a mut W,
    previous_cr: bool,
}

impl<'a, W: Write> TerminalWriter<'a, W> {
    #[doc(hidden)]
    pub fn new(output: &'a mut W) -> Self {
        Self {
            output,
            previous_cr: false,
        }
    }
}

impl<W: Write> Write for TerminalWriter<'_, W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for segment in text.split_inclusive('\n') {
            if let Some(line) = segment.strip_suffix('\n') {
                self.output.write_str(line)?;
                let has_cr = if line.is_empty() {
                    self.previous_cr
                } else {
                    line.ends_with('\r')
                };
                if !has_cr {
                    self.output.write_char('\r')?;
                }
                self.output.write_char('\n')?;
                self.previous_cr = false;
            } else {
                self.output.write_str(segment)?;
                if !segment.is_empty() {
                    self.previous_cr = segment.ends_with('\r');
                }
            }
        }
        Ok(())
    }
}

/// Writes formatted text to the configured terminal, if one is available.
///
/// Formatting errors are ignored. If no terminal is configured, this macro
/// produces no output.
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        if let Some(term) = $crate::TERMINAL.lock().as_mut() {
            let mut output = $crate::framebuffer::TerminalWriter::new(term);
            let _ = core::fmt::write(&mut output, format_args!($($arg)*));
        }
    }};
}

/// Writes formatted text followed by a newline to the configured terminal.
///
/// Called without arguments, it writes only a newline. Formatting errors are
/// ignored, and no output is produced if no terminal is configured.
#[macro_export]
macro_rules! println {
    () => { $crate::print!("\n") };
    ($($arg:tt)*) => { $crate::print!("{}\n", format_args!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::{FramebufferError, Rect, ScreenData, TerminalWriter};
    use core::fmt::Write;
    use os_terminal::DrawTarget;
    #[test]
    fn terminal_writer_normalizes_line_feeds_across_writes() {
        let mut output = String::new();
        let mut writer = TerminalWriter::new(&mut output);
        writer.write_str("one\nTwo\r").unwrap();
        writer.write_str("").unwrap();
        writer.write_str("\nthree\n").unwrap();
        assert_eq!(output, "one\r\nTwo\r\nthree\r\n");
    }
    #[test]
    fn viewport_clips_drawing_to_panel_bounds() {
        let mut pixels = [0u32; 16]; // 4x4
        {
            let mut screen = unsafe {
                ScreenData::from_raw_parts(pixels.as_mut_ptr().cast(), 64, 4, 4, 16).unwrap()
            };
            let mut panel = screen.viewport(Rect::new(1, 1, 2, 2));
            // Tente de déborder volontairement : doit rester confiné à (1..3, 1..3)
            panel.fill_rect(Rect::new(0, 0, 10, 10), (0x11, 0x22, 0x33));
        }
        let expected_color = 0x0011_2233;
        assert_eq!(pixels[0], 0);
        assert_eq!(pixels[5], expected_color); // (1, 1)
        assert_eq!(pixels[6], expected_color); // (2, 1)
        assert_eq!(pixels[9], expected_color); // (1, 2)
        assert_eq!(pixels[10], expected_color); // (2, 2)
        assert_eq!(pixels[15], 0);
    }

    #[test]
    fn framebuffer_draws_in_bounds_with_padded_rows() {
        let mut pixels = [0u32; 5];
        {
            // SAFETY: The array is exclusively owned and remains alive until
            // the framebuffer goes out of scope before the assertions.
            let mut screen = unsafe {
                ScreenData::from_raw_parts(pixels.as_mut_ptr().cast(), 20, 2, 2, 12).unwrap()
            };
            assert_eq!(screen.size(), (2, 2));
            screen.draw_pixel(0, 0, (1, 2, 3));
            screen.draw_pixel(1, 1, (4, 5, 6));
        }
        assert_eq!(pixels, [0x010203, 0, 0, 0, 0x040506]);
    }

    #[test]
    fn viewport_draws_and_clips_8x8_text() {
        let mut pixels = [0u32; 10 * 10];
        {
            let mut screen = unsafe {
                ScreenData::from_raw_parts(pixels.as_mut_ptr().cast(), 400, 10, 10, 40).unwrap()
            };
            let mut vp = screen.viewport(Rect::new(1, 1, 8, 8));
            // Glyphe plein sur la première ligne uniquement
            vp.draw_text_8x8(0, 0, "AB", (0xFF, 0x00, 0x00), |_| {
                [0xFF, 0, 0, 0, 0, 0, 0, 0]
            });
        }
        // Ligne y=1, x=1..9 doit être rouge ; x=0 et x=9 restent à 0 (clipping)
        assert_eq!(pixels[10], 0);
        assert_eq!(pixels[11], 0x00FF_0000);
        assert_eq!(pixels[18], 0x00FF_0000);
        assert_eq!(pixels[19], 0);
    }
    #[test]
    fn framebuffer_rejects_invalid_layouts() {
        let mut pixels = [0u32; 8];
        let ptr = pixels.as_mut_ptr().cast::<u8>();
        // SAFETY: Successful results would own this array exclusively; all
        // cases here fail validation before any memory access.
        unsafe {
            assert!(matches!(
                ScreenData::from_raw_parts(core::ptr::null_mut(), 32, 1, 1, 4),
                Err(FramebufferError::NullPointer)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr.add(1), 31, 1, 1, 4),
                Err(FramebufferError::UnalignedPointer)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr, 32, 0, 1, 4),
                Err(FramebufferError::InvalidDimensions)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr, 32, 2, 1, 4),
                Err(FramebufferError::InvalidPitch)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr, 32, 1, 1, 5),
                Err(FramebufferError::InvalidPitch)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr, 4, 2, 1, 8),
                Err(FramebufferError::BufferTooSmall)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr, 32, usize::MAX, 1, 4),
                Err(FramebufferError::LayoutOverflow)
            ));
            assert!(matches!(
                ScreenData::from_raw_parts(ptr, 32, 1, usize::MAX, 4),
                Err(FramebufferError::LayoutOverflow)
            ));
        }
    }

    #[test]
    fn framebuffer_rejects_out_of_bounds_pixels() {
        let mut pixels = [0u32; 4];
        {
            // SAFETY: The buffer stays alive and exclusively owned until the
            // framebuffer goes out of scope.
            let mut screen = unsafe {
                ScreenData::from_raw_parts(pixels.as_mut_ptr().cast(), 16, 2, 2, 8).unwrap()
            };
            for (x, y) in [(2, 0), (0, 2), (usize::MAX, usize::MAX)] {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    screen.draw_pixel(x, y, (255, 255, 255));
                }));
                assert!(result.is_err());
            }
        }
        assert_eq!(pixels, [0; 4]);
    }

    #[test]
    fn static_pixel_buffer_constructor_checks_capacity() {
        let pixels = Box::leak(Box::new([0u32; 2]));
        assert!(matches!(
            ScreenData::from_pixels(pixels, 2, 2, 8),
            Err(FramebufferError::BufferTooSmall)
        ));

        let pixels = Box::leak(Box::new([0u32; 4]));
        let mut screen = ScreenData::from_pixels(pixels, 2, 2, 8).unwrap();
        screen.draw_pixel(1, 1, (1, 2, 3));
        assert_eq!(screen.size(), (2, 2));
    }
}
