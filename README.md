# rp-engine

An exploratory, Rust-native engine for a single-player, turn-based role-playnig game in the style of Baldur's Gate 3,
where a local language model plays the dungeon master and the NPCs. The engine's edge is leanness: the model and the
renderer share one GPU and one memory budget, and the engine decides who gets them, slice by slice.

The design and the cost estimates are in the [engine assessment](https://claude.ai/code/artifact/6ffc448e-b1f2-4d74-bede-fae340d9e508);
the layout is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Crates

| Crate | What it does | Status |
| --- | --- | --- |
| `rp-core` | Rules, seeded dice, the command and event API; the only authority over game state | A melee combat slice: initiative, movement, attacks, criticals, replay |
| `rp-sched` | The memory budget and the frame planner that splits GPU time between frames and model decode steps | Logic and tests; defaults await the benchmark |
| `rp-infer` | One step-at-a-time interface for inference backends | Interface and a scripted stand-in; candle and llama.cpp backends next |

No crate has a dependency yet.

## Commands

- `cargo test`: every unit and integration test (under a second).
- `cargo clippy --all-targets -- -D warnings`: lint, pedantic, no warnings allowed.
- `cargo fmt --check`: formatting.

The same three run in CI on Linux and macOS.
