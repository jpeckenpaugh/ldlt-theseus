# ldlt-theseus

A deterministic, `no_std`, allocation-free state machine for **Theseus**, Claude
Shannon's 1950 relay-based maze-solving mouse.

The 5×5 maze is reconfigurable, the goal can be any cell, and each cell stores a
2-bit last-exit direction. The crate exposes both the historical explore/goal
strategy and an action-driven surface for evaluating learned policies.

## Install

```toml
[dependencies]
ldlt-theseus = "0.1"
```

The library name is `ldlt_theseus`.

## Quick start

```rust
use ldlt_theseus::{Action, Cell, Direction, Maze, Status, Theseus};

let start = Cell::new(0, 0).unwrap();
let goal = Cell::new(4, 4).unwrap();
let mut mouse = Theseus::new(Maze::open(), start, goal);

let result = mouse.apply(Action::Move(Direction::East));
assert!(result.moved);
assert_eq!(mouse.position(), Cell::new(0, 1).unwrap());

// Run Shannon's own explore/goal strategy.
let steps = mouse.run_autopilot(100_000);
assert!(steps.is_some());
assert_eq!(mouse.status(), Status::Solved);
```

## Surface

- Historical `autopilot_step`, `run_autopilot`, and `run_autopilot_summary`.
- Action-driven `apply(Action::Move(dir))` for RL and policy evaluation.
- Reconfigurable mazes with boundary enforcement and ASCII parsing.
- Relay-memory inspection, goal runs, timeout back to exploration.
- `Policy` trait, deterministic `RandomPolicy`, and `state_key`.
- Canonical 168-float observation and action/open masks.

The crate is dependency-free at runtime, `#![no_std]`, allocation-free, and
`#![forbid(unsafe_code)]`.

## Testing

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --target wasm32-unknown-unknown
```

The suite covers the historical strategy, action surface, bump/memory behavior,
goal-mode timeout, ASCII parsing, random policy determinism, and sampled mazes.

## Lineage

Extracted from `theseus-sm` in
[`jpeckenpaugh/theseus`](https://github.com/jpeckenpaugh/theseus). The engine
source and behavior are unchanged.

## License

MIT OR Apache-2.0 — see [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
