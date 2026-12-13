use core::fmt::{self, Write};

use os_terminal::{DrawTarget, Rgb, Terminal};
use spin::Mutex;

/// Framebuffer information used by the pixel drawing backend.
pub struct ScreenData {
    /// Pointer to the start of writable framebuffer memory.
    pub ptr: *mut u8,
    /// Framebuffer width in pixels.
    pub width: u64,
    /// Framebuffer height in pixels.
    pub height: u64,
    /// Byte distance between the start of consecutive framebuffer rows.
    pub pitch: u64,
}

// SAFETY: ScreenData is transferred to the terminal that owns its framebuffer;
// the OS must keep that memory valid for the terminal's lifetime.
unsafe impl Send for ScreenData {}
// SAFETY: Terminal access is serialized by TERMINAL's mutex, so framebuffer
// writes through the shared terminal cannot happen concurrently.
unsafe impl Sync for ScreenData {}

impl DrawTarget for ScreenData {
    fn size(&self) -> (usize, usize) {
        (
            usize::try_from(self.width).unwrap_or(0),
            usize::try_from(self.height).unwrap_or(0),
        )
    }

    #[inline]
    fn draw_pixel(&mut self, x: usize, y: usize, color: Rgb) {
        let screen_x = u64::try_from(x).unwrap_or(0);
        let screen_y = u64::try_from(y).unwrap_or(0);
        let offset = (screen_y * self.pitch) + (screen_x * 4);
        let offset_usize = usize::try_from(offset).unwrap_or(0);
        // SAFETY: The OS-provided framebuffer pointer must be aligned, writable,
        // and valid for the dimensions and pitch supplied to ScreenData.
        #[allow(clippy::cast_ptr_alignment)]
        unsafe {
            let pixel_ptr = self.ptr.add(offset_usize).cast::<u32>();
            let raw_color =
                (u32::from(color.0) << 16) | (u32::from(color.1) << 8) | u32::from(color.2);
            *pixel_ptr = raw_color;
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
    use super::TerminalWriter;
    use core::fmt::Write;

    #[test]
    fn terminal_writer_normalizes_line_feeds_across_writes() {
        let mut output = String::new();
        let mut writer = TerminalWriter::new(&mut output);
        writer.write_str("one\nTwo\r").unwrap();
        writer.write_str("").unwrap();
        writer.write_str("\nthree\n").unwrap();
        assert_eq!(output, "one\r\nTwo\r\nthree\r\n");
    }
}
