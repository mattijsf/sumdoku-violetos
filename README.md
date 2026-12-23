# Sumdoku for VioletOS

Native Rust daily Japanese sums puzzle for VioletOS, matching the daily puzzles, rules, and UX of [somdoku.nl](https://somdoku.nl) by [mattix.io](https://mattix.io).

## Rules
- Every row and column holds each digit from `1` to `4` exactly once.
- Every row and column has exactly one black cell.
- The numbers along the top and left edges are the sums of the groups of digits between black cells, in order.
- Your score is your active playing time. The clock pauses automatically when you pause, open the rules, or leave the app.

## Features
- **Identical daily puzzles**: Deterministic `FNV-1a` + `mulberry32` generator and line-by-line constraint-propagation solver matching `somdoku.nl`.
- **Two input modes**: Tap a cell and use the keypad, or **hold a cell (350 ms) and slide** to pick a value in one gesture.
- **Two themes**: Switch between the OS-integrated VioletOS theme (inheriting live Faceplate colors) and the original purple/yellow **Somdoku** theme.
- **Offline & persistent**: Zero network permissions required; saves progress, theme preference, and daily streak locally in `/data/sumdoku`.

## Publishing to VioletOS
Push `Cargo.toml`, `app.txt`, and `src/main.rs` to a public GitHub repository tagged with the `violetos` topic.
