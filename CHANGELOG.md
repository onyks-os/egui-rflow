# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-24

### Added

- `Canvas`: a pan-and-zoom canvas on `egui::Scene`, with a toolbar (zoom out,
  zoom in, the zoom level, Fit), view changes that glide, following the
  content when it grows, and a dotted background.
- `Motion`: nodes glide to their new place when the layout changes, and new
  ones grow and fade in; nothing moves with egui's animations turned off.
- `fitted`, `zoomed` and `bounds`, the view helpers `Canvas` uses.

The code comes from the desktop app of
[OpSecMap](https://github.com/onyks-os/OpSecMap), relicensed under MIT.

[Unreleased]: https://github.com/onyks-os/egui-rflow/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/onyks-os/egui-rflow/releases/tag/v0.1.0
