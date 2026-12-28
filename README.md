# egui-rflow

[![CI](https://github.com/onyks-os/egui-rflow/actions/workflows/ci.yml/badge.svg)](https://github.com/onyks-os/egui-rflow/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/egui-rflow.svg)](https://crates.io/crates/egui-rflow)
[![docs.rs](https://img.shields.io/docsrs/egui-rflow)](https://docs.rs/egui-rflow)

A canvas for node graphs in [egui](https://github.com/emilk/egui), built on
`egui::Scene`. It depends only on egui.

- **Pan and zoom**: drag the background to move; Ctrl with the scroll wheel,
  or a pinch, zooms around the pointer. A toolbar zooms out, zooms in, shows
  the zoom and fits the content; Tab reaches every button, and `-`, `+` and
  `0` zoom from the keyboard.
- **Gliding views**: zooming and fitting glide instead of jumping, and the
  view follows the content when it grows. Fitting never zooms in past 100 %.
- **Gliding nodes**: `Motion` remembers where each node was drawn. When the
  layout changes, a moved node glides to its new place, a new one grows and
  fades in, and a removed one is forgotten.
- **Go to a node**: `show_rect` glides to any rectangle, zooming out only if
  it does not fit; use it for search results.
- **Edges**: `edge` draws a curved edge with an arrowhead between two nodes,
  dashed when it goes back up; `edge_through` leads it around other nodes.
- **Sharp text**: `text` and `wrapped_text` draw letters at their real size on
  the screen, so they are not blurred when zoomed.
- **Respects the user**: with egui's animations off
  (`Style::animation_time` at zero), everything moves at once.
- **Dotted background** that moves with the content, so panning is visible
  over empty space.

The crate draws no nodes and computes no layout: give it the place of each
node, from any layout, and draw them where it says. Clicks and drags then
land on what the user sees.

## Use

```toml
[dependencies]
egui-rflow = "0.3"
```

The example in the [documentation](https://docs.rs/egui-rflow) shows the
whole loop: places in, `Motion`, drawn rectangles out.

| egui-rflow | egui | Rust |
| :--- | :--- | :--- |
| 0.1 to 0.3 | 0.38 | 1.95 or later |

## Status

Version 0.3, used by the desktop app of
[OpSecMap](https://github.com/onyks-os/OpSecMap). The API may change before
1.0; every change is in the [changelog](CHANGELOG.md).

## License

[MIT](LICENSE).
