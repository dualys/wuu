use core::fmt::{self, Write};

/// Fixed-capacity text buffer stored inline without heap allocation.
///
/// The capacity `N` is measured in bytes. Text written beyond the remaining
/// capacity is truncated.
pub struct StackString<const N: usize> {
    buf: [u8; N],
    len: usize,
    truncated: bool,
}

impl<const N: usize> StackString<N> {
    /// Creates an empty buffer with a capacity of `N` bytes.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
            truncated: false,
        }
    }

    /// Returns the buffered bytes as a string.
    ///
    /// # Panics
    /// if contains valid UTF-8
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).expect("StackString contains valid UTF-8")
    }
}

impl<const N: usize> Default for StackString<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Write for StackString<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.truncated {
            return Ok(());
        }
        let remaining = N.saturating_sub(self.len);
        let mut to_copy = s.len().min(remaining);
        while !s.is_char_boundary(to_copy) {
            to_copy -= 1;
        }
        self.buf[self.len..self.len + to_copy].copy_from_slice(&s.as_bytes()[..to_copy]);
        self.len += to_copy;
        self.truncated = to_copy < s.len();
        Ok(())
    }
}

/// Formats text into a [`StackString`] with a capacity of 256 bytes.
///
/// The returned buffer may contain truncated text if the formatted output
/// exceeds its capacity.
#[macro_export]
macro_rules! format_stack {
    ($($arg:tt)*) => {{
        let mut s = $crate::StackString::<256>::new();
        let _ = core::fmt::write(&mut s, format_args!($($arg)*));
        s
    }};
}

#[cfg(test)]
mod tests {
    use super::StackString;
    use core::fmt::Write;

    #[test]
    fn stores_text_up_to_capacity() {
        let mut value = StackString::<5>::new();
        write!(&mut value, "abcdef").unwrap();

        assert_eq!(value.as_str(), "abcde");
    }

    #[test]
    fn truncates_at_utf8_boundary_and_preserves_prefix_across_writes() {
        let mut value = StackString::<4>::new();
        value.write_str("abéé").unwrap();
        value.write_str("z").unwrap();
        assert_eq!(value.as_str(), "abé");

        let mut value = StackString::<2>::new();
        value.write_str("aé").unwrap();
        value.write_str("z").unwrap();
        assert_eq!(value.as_str(), "a");
    }

    #[test]
    fn default_creates_an_empty_buffer() {
        let value = StackString::<4>::default();

        assert_eq!(value.as_str(), "");
    }

    #[test]
    fn format_macro_formats_into_the_fixed_buffer() {
        let value = crate::format_stack!("branch={} status={}", "main", "clean");

        assert_eq!(value.as_str(), "branch=main status=clean");
    }
}
