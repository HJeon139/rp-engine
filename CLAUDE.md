# CLAUDE.md: rp-engine

An exploratory Rust-native game engine for a BG3-style turn-based RPG with a local LLM as DM and NPCs. Read
`README.md` and `docs/ARCHITECTURE.md` first. When in doubt about a game design, copy Baldur's Gate 3.

## Commands
`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`. All three must pass before a commit.

## Invariants
1. **Models never roll dice.** All randomness comes from `rp_core::Rng`, seeded. A seed plus the command log replays a game.
2. **The engine is the only authority.** Front ends and models send `Command`s; `Engine::apply` validates them and
   answers with `Event`s. A rejected command changes nothing.
3. **Rust-native first.** Prefer Rust crates; any C or C++ dependency (llama.cpp is the expected one) is named in
   `docs/ARCHITECTURE.md` with why, and sits behind a Rust interface so it can be replaced.
4. **One GPU, one budget.** The model and the renderer share memory and GPU time through `rp-sched`; no part allocates
   GPU memory or submits GPU work outside it once the renderer exists.
5. **Layering.** `rp-core` depends on nothing. `rp-sched` and `rp-infer` do not depend on the renderer. The renderer
   and the app sit on top.

## Conventions
- Conventional Commits (`feat(core): …`, `fix(sched): …`).
- `unsafe` is forbidden workspace-wide until a crate needs it (the Metal path will), and then only in that crate.
- Every public item has a doc comment; a comment above a block says why, not what.
- Files stay under 400 lines; one concern per module.
- Tests are deterministic: fixed seeds, no wall-clock timing.
