# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.2] - 2026-12-28

### Changed

- Content that is fitted in view stays fitted when the canvas gets another
  size, for example when a side panel closes. A view the user moved or zoomed is
  left alone.

## [0.3.1] - 2026-12-28

### Added

- `edge_through` and `path`: an edge that goes through places the layout keeps
  free, so it does not run behind other nodes.

## [0.3.0] - 2026-12-28

### Added

- `text` and `wrapped_text`: text on the canvas that is sharp at every zoom.
  egui draws letters for 100 % and stretches them. `wrapped_text` fills a
  number of rows, breaks them at the same words at every zoom, and ends text
  that does not fit with "…".

## [0.2.0] - 2026-12-25

### Added

- `Canvas::show_rect` and `shown`: glide to show a rectangle, such as a
  search result, at the same zoom if it fits, zoomed out if not.
- The keys `-`, `+` (or `=`) and `0` zoom out, zoom in and go back to 100 %,
  unless a text field has the keyboard; the toolbar's tooltips name them.
  `Canvas::with_keys(false)` turns them off.
- `curve` and `edge`: a curved edge with an arrowhead between two nodes,
  dashed when it goes back up.

### Changed

- Zooming twice in a row during a glide now zooms from where the glide is
  going, not from where it is.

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

[Unreleased]: https://github.com/onyks-os/egui-rflow/compare/v0.3.1...HEAD
[0.3.1]: https://github.com/onyks-os/egui-rflow/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/onyks-os/egui-rflow/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/onyks-os/egui-rflow/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/onyks-os/egui-rflow/releases/tag/v0.1.0
