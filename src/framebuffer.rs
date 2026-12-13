use core::fmt::{self, Write};

use os_terminal::{DrawTarget, Rgb, Terminal};
use spin::Mutex;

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
    use super::{FramebufferError, ScreenData, TerminalWriter};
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
