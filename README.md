# Sumdoku for VioletOS

Native Rust daily Japanese sums puzzle for [VioletOS](https://github.com/Immortal-Protocols/VioletOS), matching the daily puzzles, rules, and UX of [somdoku.nl](https://somdoku.nl) by [mattix.io](https://mattix.io).

- **Repository**: [github.com/mattijsf/sumdoku-violetos](https://github.com/mattijsf/sumdoku-violetos)
- **Web version**: [somdoku.nl](https://somdoku.nl)
- **Author**: [mattix.io](https://mattix.io)

## Screenshots

Captured on VioletOS Preview (`0b23070`) on **2026-12-24**. Sumdoku includes **two switchable themes** (toggle via the 2×2 swatch button in the header):

### VioletOS theme (default)
Inherits live VioletOS Faceplate colors so the app blends seamlessly with the system status bar and OS appearance.

<p align="center">
  <img src="screenshots/play-os.png" alt="Sumdoku partially filled board in VioletOS theme" width="180" />
  <img src="screenshots/picker-os.png" alt="Sumdoku hold-and-slide picker in VioletOS theme" width="180" />
  <img src="screenshots/done-os.png" alt="Sumdoku result and 5x5 timeline in VioletOS theme" width="180" />
  <img src="screenshots/solved-os.png" alt="Sumdoku solved board in VioletOS theme" width="180" />
</p>

### Somdoku theme
Optional dark purple theme inspired by [somdoku.nl](https://somdoku.nl), with raised yellow playing tiles, violet accents, and per-digit celebration colors once solved.

<p align="center">
  <img src="screenshots/play-somdoku.png" alt="Sumdoku partially filled board in Somdoku theme" width="180" />
  <img src="screenshots/picker-somdoku.png" alt="Sumdoku hold-and-slide picker in Somdoku theme" width="180" />
  <img src="screenshots/done-somdoku.png" alt="Sumdoku result and 5x5 timeline in Somdoku theme" width="180" />
  <img src="screenshots/solved-somdoku.png" alt="Sumdoku solved board with per-digit colors in Somdoku theme" width="180" />
</p>

## Rules
- Every row and column holds each digit from `1` to `4` exactly once.
- Every row and column has exactly one black cell.
- The numbers along the top and left edges are the sums of the groups of digits between black cells, in order.
- Your score is your active playing time. The clock pauses automatically when you pause, open the rules, or leave the app.

## Features
- **Identical daily puzzles**: Deterministic `FNV-1a` + `mulberry32` generator and line-by-line constraint-propagation solver matching [somdoku.nl](https://somdoku.nl).
- **Two input modes**: Tap a cell and use the keypad, or **hold a cell (350 ms) and slide** to pick a value in one gesture.
- **Two themes**: Switch between the OS-integrated VioletOS theme (inheriting live Faceplate colors) and the original purple/yellow **Somdoku** theme.
- **Custom Home icon**: Registers a symmetric 16×16 dot-matrix 2×2 Sumdoku grid icon via `fp::look::set_own_icon`.
- **Offline & persistent**: Zero network permissions required; saves progress, theme preference, and daily streak locally in `/data/sumdoku`.

## Publishing to VioletOS
This repository is structured for direct VioletOS installation (`Cargo.toml`, `app.txt`, and `src/main.rs` at the root, tagged with the `violetos` topic).

## License & Attribution
Licensed under the [Apache License 2.0](LICENSE). Any clones, mods, or redistributions must retain the attribution notices in [NOTICE](NOTICE) crediting Mattijs ([mattix.io](https://mattix.io)) and [somdoku.nl](https://somdoku.nl).
