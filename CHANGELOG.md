# Changelog

## 0.3.0 (unreleased)

### Changed

- **Breaking:** Construct `ScreenData` with `from_pixels` or unsafe
  `from_raw_parts` instead of public fields. The framebuffer layout is
  validated, and drawing outside its bounds panics.
- The minimum supported Rust version is 1.96. The published `noun` 0.1.0
  dependency does not compile with earlier versions, including Rust 1.88.
- The dashboard example reports changed pixels rather than bytes.

### Added

- Event-driven spinners, tree rendering, filtered logging and reusable themes.
- Dashboard redraw using the configured terminal's current dimensions.
- Rust API documentation and executable examples.
- CI checks for Rust 1.96 and the `x86_64-unknown-none` bare-metal target.

### Fixed

- Status lines, terminal newlines, Unicode-aware table alignment, UTF-8
  truncation and progress-bar refreshes.
