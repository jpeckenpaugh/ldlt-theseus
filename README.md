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

## Example

`examples/maze_replay.rs` is a host-side (`std`) replay harness. It reads the
checked-in case manifest [`examples/cases.txt`](examples/cases.txt) (maze, start,
goal and step budget), runs the built-in strategy twice on fresh machines, and
replays every recorded move through `apply(Action::Move(dir))` on another fresh
machine:

```sh
cargo run --example maze_replay
```

The manifest covers `getty.maze` and `video1.maze` (open cases), plus
`getty_sealed.maze`, where the goal is walled off. The harness also replays a
hand-written blocked sequence (`S E E N` on `getty.maze`: one move, two bumps
against the wall beside `(1,0)`, one move back) and the shortest open paths
(`SSSESEEE` on `getty.maze`, `SESWSSEEEE` on `video1.maze`).

### Outcome semantics

Outcomes are decided in the example, not in the library:

| Outcome | Meaning |
|---|---|
| `Solved` | `run_autopilot_summary` returned `Some(summary)` within the budget. |
| `Unreachable` | The budget ran out (`None`, `Status::Running`) and a host-side breadth-first search finds no path from start to goal. |
| `BudgetExhausted` | The budget ran out on a maze where the goal is reachable. |

The core has no "unreachable" status: the built-in strategy never gives up on
its own, so an unreachable goal only terminates when the budget runs out. Keep
such budgets small. The harness skips `timed_out` events (they never reach
`apply`) and only replays explore-mode runs, because `apply` does not reproduce
the goal-mode timeout. Reachability, case parsing and filesystem access stay in
the example; the library core remains `no_std`, allocation-free and free of
filesystem access.

## Container

A pinned Rust development image (`rust:1.99.1-slim-bookworm`) runs the tests and
the replay example offline:

```sh
docker build -t ldlt-theseus-dev .
docker run --rm ldlt-theseus-dev
# or: make container
```

A `.devcontainer/devcontainer.json` delegates to the same `Dockerfile`.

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
cargo run --example maze_replay
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --target wasm32-unknown-unknown
```

The suite covers the historical strategy, action surface, bump/memory behavior,
goal-mode timeout, ASCII parsing, random policy determinism, sampled mazes, and
the replay example cases.

## Lineage

Extracted from `theseus-sm` in
[`jpeckenpaugh/theseus`](https://github.com/jpeckenpaugh/theseus). The engine
source and behavior are unchanged.

## License

MIT OR Apache-2.0 — see [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
