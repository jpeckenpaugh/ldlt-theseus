//! Host-side replay harness for `ldlt-theseus`.
//!
//! Reads the checked-in case manifest (`examples/cases.txt`: maze, start, goal
//! and step budget), runs the built-in strategy twice on fresh machines to
//! check determinism, and replays every recorded move through
//! [`Theseus::apply`] with [`Action::Move`] on another fresh machine.
//!
//! Outcomes are decided here, not in the library: the core has no
//! "unreachable" status, so a host-side breadth-first search separates
//! [`Outcome::Unreachable`] from [`Outcome::BudgetExhausted`] when
//! `run_autopilot_summary` returns `None`.
//!
//! Only `std` is used, and only in this example. The library core stays
//! `no_std`, allocation-free and free of filesystem access.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ldlt_theseus::{Action, Cell, Direction, Maze, RunSummary, Status, Theseus};

const GETTY: &str = "tests/fixtures/getty.maze";
const VIDEO1: &str = "tests/fixtures/video1.maze";

/// Host-side outcome of one autopilot run against a fixed step budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// The autopilot reached the goal within the budget.
    Solved(RunSummary),
    /// The budget ran out and a host-side search shows no path to the goal.
    Unreachable,
    /// The budget ran out on a maze where the goal is reachable.
    BudgetExhausted,
}

impl Outcome {
    fn label(self) -> &'static str {
        match self {
            Outcome::Solved(_) => "Solved",
            Outcome::Unreachable => "Unreachable",
            Outcome::BudgetExhausted => "BudgetExhausted",
        }
    }
}

/// Everything observed from one autopilot run, used to compare repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaseRun {
    outcome: Outcome,
    status: Status,
    position: Cell,
    run_moves: u32,
    state_key: u128,
}

/// One recorded autopilot decision, as seen through `StepResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RecordedStep {
    from: Cell,
    to: Cell,
    direction: Direction,
    moved: bool,
    bumped: bool,
    reached_goal: bool,
}

/// Summary of checking an autopilot run against an `apply` replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ReplayReport {
    recorded: usize,
    timeouts_skipped: usize,
    moved: u32,
    bumped: u32,
}

struct Case {
    name: String,
    maze: Maze,
    start: Cell,
    goal: Cell,
    budget: u32,
}

fn ensure(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn cell(row: u8, col: u8) -> Cell {
    Cell::new(row, col).expect("cell is on the 5x5 grid")
}

fn package_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn manifest_argument(args: &[String]) -> Result<PathBuf, String> {
    match args {
        [] => Ok(package_root().join("examples").join("cases.txt")),
        [flag, path] if flag == "--manifest" => Ok(PathBuf::from(path)),
        [path] if !path.starts_with('-') => Ok(PathBuf::from(path)),
        _ => Err("usage: maze_replay [--manifest <path>]".to_string()),
    }
}

fn parse_coordinate(text: &str, what: &str, context: &str) -> Result<u8, String> {
    text.parse::<u8>()
        .map_err(|_| format!("{context}: invalid {what} {text:?}"))
}

fn parse_cell(row: &str, col: &str, what: &str, context: &str) -> Result<Cell, String> {
    let row = parse_coordinate(row, what, context)?;
    let col = parse_coordinate(col, what, context)?;
    Cell::new(row, col)
        .ok_or_else(|| format!("{context}: {what} ({row},{col}) is outside the 5x5 grid"))
}

fn load_cases(manifest: &Path) -> Result<Vec<Case>, String> {
    let root = package_root();
    let text = fs::read_to_string(manifest)
        .map_err(|err| format!("cannot read manifest {}: {err}", manifest.display()))?;
    let mut cases = Vec::new();
    let mut names = BTreeSet::new();

    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let context = format!("{}:{line_number}", manifest.display());
        let columns: Vec<&str> = line.split_whitespace().collect();
        if columns.len() != 7 {
            return Err(format!(
                "{context}: expected 7 columns \
                 (name maze start_row start_col goal_row goal_col budget), found {}",
                columns.len()
            ));
        }
        let name = columns[0].to_string();
        if !names.insert(name.clone()) {
            return Err(format!("{context}: duplicate case name {name:?}"));
        }
        let maze_path = root.join(columns[1]);
        let maze_text = fs::read_to_string(&maze_path)
            .map_err(|err| format!("{context}: cannot read maze {}: {err}", maze_path.display()))?;
        let maze = Maze::from_ascii(&maze_text)
            .map_err(|err| format!("{context}: maze {}: {err}", maze_path.display()))?;
        let start = parse_cell(columns[2], columns[3], "start", &context)?;
        let goal = parse_cell(columns[4], columns[5], "goal", &context)?;
        let budget = columns[6]
            .parse::<u32>()
            .map_err(|_| format!("{context}: invalid budget {:?}", columns[6]))?;
        if budget == 0 {
            return Err(format!("{context}: budget must be greater than zero"));
        }
        cases.push(Case {
            name,
            maze,
            start,
            goal,
            budget,
        });
    }

    if cases.is_empty() {
        return Err(format!(
            "{}: manifest contains no cases",
            manifest.display()
        ));
    }
    Ok(cases)
}

fn load_maze(relative_path: &str) -> Result<Maze, String> {
    let path = package_root().join(relative_path);
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("cannot read maze {}: {err}", path.display()))?;
    Maze::from_ascii(&text).map_err(|err| format!("maze {}: {err}", path.display()))
}

/// Host-side reachability check; deliberately kept out of the core library.
fn reachable(maze: &Maze, start: Cell, goal: Cell) -> bool {
    let mut seen = [false; 25];
    let mut stack = [start; 25];
    let mut len = 1usize;
    seen[start.index()] = true;

    while len > 0 {
        len -= 1;
        let current = stack[len];
        if current == goal {
            return true;
        }
        for dir in Direction::ALL {
            if !maze.has_wall(current, dir) {
                if let Some(next) = current.neighbor(dir) {
                    if !seen[next.index()] {
                        seen[next.index()] = true;
                        stack[len] = next;
                        len += 1;
                    }
                }
            }
        }
    }
    false
}

fn run_case_once(case: &Case, goal_reachable: bool) -> CaseRun {
    let mut machine = Theseus::new(case.maze, case.start, case.goal);
    let summary = machine.run_autopilot_summary(case.budget);
    let outcome = match summary {
        Some(summary) => Outcome::Solved(summary),
        None if goal_reachable => Outcome::BudgetExhausted,
        None => Outcome::Unreachable,
    };
    CaseRun {
        outcome,
        status: machine.status(),
        position: machine.position(),
        run_moves: machine.run_moves(),
        state_key: machine.state_key(),
    }
}

fn parse_directions(text: &str) -> Result<Vec<Direction>, String> {
    let mut out = Vec::new();
    for ch in text.chars() {
        let direction = match ch {
            'N' => Direction::North,
            'E' => Direction::East,
            'S' => Direction::South,
            'W' => Direction::West,
            other => return Err(format!("unknown direction {other:?}")),
        };
        out.push(direction);
    }
    Ok(out)
}

/// Record the autopilot's moves and replay them through `apply(Action::Move)`.
///
/// `autopilot_step` emits goal-mode timeout events (`timed_out = true`) that
/// never reach `apply`; they are skipped. Goal-mode runs are not replayed
/// because `apply` has no mode or timeout state.
fn replay_case(case: &Case) -> Result<ReplayReport, String> {
    let name = &case.name;
    let mut autopilot = Theseus::new(case.maze, case.start, case.goal);
    let mut recorded: Vec<RecordedStep> = Vec::new();
    let mut timeouts_skipped = 0usize;

    for _ in 0..case.budget {
        let Some(result) = autopilot.autopilot_step() else {
            break;
        };
        ensure(
            result.valid,
            format!("{name}: autopilot returned an invalid step"),
        )?;
        if result.timed_out {
            timeouts_skipped += 1;
            continue;
        }
        recorded.push(RecordedStep {
            from: result.from,
            to: result.to,
            direction: result.direction,
            moved: result.moved,
            bumped: result.bumped,
            reached_goal: result.reached_goal,
        });
    }

    let mut replay = Theseus::new(case.maze, case.start, case.goal);
    let mut moved = 0u32;
    let mut bumped = 0u32;

    for (index, step) in recorded.iter().enumerate() {
        ensure(
            replay.status() == Status::Running,
            format!("{name}: recorded step {index} occurs after the replay was solved"),
        )?;
        ensure(
            replay.position() == step.from,
            format!(
                "{name}: step {index} recorded from {} but replay is at {}",
                step.from,
                replay.position()
            ),
        )?;
        // Wall invariant: a recorded move happens exactly when the side is open.
        let open = !case.maze.has_wall(step.from, step.direction);
        ensure(
            step.moved == open,
            format!(
                "{name}: step {index} moved={} but the wall is open={open} from {} facing {}",
                step.moved, step.from, step.direction
            ),
        )?;
        let expected_to = if open {
            step.from
                .neighbor(step.direction)
                .ok_or_else(|| format!("{name}: step {index} points off the board"))?
        } else {
            step.from
        };
        ensure(
            step.to == expected_to,
            format!(
                "{name}: step {index} recorded to {} but expected {expected_to}",
                step.to
            ),
        )?;

        let result = replay.apply(Action::Move(step.direction));
        ensure(
            result.valid,
            format!("{name}: replay step {index} was rejected"),
        )?;
        ensure(
            result.from == step.from
                && result.to == step.to
                && result.direction == step.direction
                && result.moved == step.moved
                && result.bumped == step.bumped
                && result.reached_goal == step.reached_goal,
            format!(
                "{name}: replay step {index} disagreed with the recorded step: \
                 replay {result:?}, recorded {step:?}"
            ),
        )?;
        if result.moved {
            ensure(
                !case.maze.has_wall(result.from, result.direction),
                format!(
                    "{name}: replay step {index} crossed a wall at {} facing {}",
                    result.from, result.direction
                ),
            )?;
            moved += 1;
        }
        if result.bumped {
            bumped += 1;
        }
    }

    ensure(
        replay.position() == autopilot.position(),
        format!(
            "{name}: replay ended at {} but autopilot ended at {}",
            replay.position(),
            autopilot.position()
        ),
    )?;
    ensure(
        replay.status() == autopilot.status(),
        format!(
            "{name}: replay status {:?} differs from autopilot {:?}",
            replay.status(),
            autopilot.status()
        ),
    )?;
    ensure(
        replay.run_moves() == autopilot.run_moves(),
        format!(
            "{name}: replay run_moves {} differs from autopilot {}",
            replay.run_moves(),
            autopilot.run_moves()
        ),
    )?;
    ensure(
        replay.state_key() == autopilot.state_key(),
        format!("{name}: replay state_key differs from autopilot"),
    )?;

    Ok(ReplayReport {
        recorded: recorded.len(),
        timeouts_skipped,
        moved,
        bumped,
    })
}

/// Direct `apply(Action::Move)` sequence on `getty.maze`: move south, bump
/// east twice against the wall beside `(1,0)`, then return north.
fn check_blocked_sequence() -> Result<(), String> {
    let maze = load_maze(GETTY)?;
    let start = cell(0, 0);
    let goal = cell(4, 4);
    let mut machine = Theseus::new(maze, start, goal);
    let steps: [(Direction, bool, bool, Cell); 4] = [
        (Direction::South, true, false, cell(1, 0)),
        (Direction::East, false, true, cell(1, 0)),
        (Direction::East, false, true, cell(1, 0)),
        (Direction::North, true, false, cell(0, 0)),
    ];

    for (index, (direction, expected_moved, expected_bumped, expected_to)) in
        steps.iter().enumerate()
    {
        let before = machine.position();
        let result = machine.apply(Action::Move(*direction));
        let context = format!("getty blocked step {index} ({direction} from {before})");
        ensure(result.valid, format!("{context}: action was rejected"))?;
        ensure(
            result.from == before,
            format!("{context}: result.from {} != {before}", result.from),
        )?;
        ensure(
            result.moved == *expected_moved && result.moved == !maze.has_wall(before, *direction),
            format!(
                "{context}: moved={} expected {} (wall open={})",
                result.moved,
                expected_moved,
                !maze.has_wall(before, *direction)
            ),
        )?;
        ensure(
            result.bumped == *expected_bumped && result.bumped == maze.has_wall(before, *direction),
            format!(
                "{context}: bumped={} expected {}",
                result.bumped, expected_bumped
            ),
        )?;
        ensure(
            result.to == *expected_to && machine.position() == *expected_to,
            format!(
                "{context}: ended at {} (machine {}), expected {expected_to}",
                result.to,
                machine.position()
            ),
        )?;
        if result.moved {
            let neighbor = before
                .neighbor(*direction)
                .ok_or_else(|| format!("{context}: moved off the board"))?;
            ensure(
                result.to == neighbor,
                format!("{context}: moved to {} instead of {neighbor}", result.to),
            )?;
            ensure(
                !maze.has_wall(before, *direction),
                format!("{context}: moved across a wall"),
            )?;
        }
    }

    ensure(
        machine.status() == Status::Running,
        format!(
            "getty blocked: expected Running, found {:?}",
            machine.status()
        ),
    )?;
    ensure(
        machine.run_moves() == 2,
        format!(
            "getty blocked: expected 2 moves, found {}",
            machine.run_moves()
        ),
    )?;
    println!(
        "blocked  {GETTY:<24} path={:<11} moved=2 bumped=2 final={} status={:?}",
        "SEEN",
        machine.position(),
        machine.status()
    );
    Ok(())
}

/// Replay a hand-written open path via `apply` and assert it solves cleanly.
fn check_open_replay(name: &str, relative_path: &str, path_text: &str) -> Result<(), String> {
    let maze = load_maze(relative_path)?;
    let directions = parse_directions(path_text)?;
    let start = cell(0, 0);
    let goal = cell(4, 4);
    let mut machine = Theseus::new(maze, start, goal);
    let mut moves = 0u32;
    let mut bumps = 0u32;

    for (index, direction) in directions.iter().enumerate() {
        let before = machine.position();
        let open = !maze.has_wall(before, *direction);
        let context = format!("{name} step {index} ({direction} from {before})");
        let result = machine.apply(Action::Move(*direction));
        ensure(result.valid, format!("{context}: action was rejected"))?;
        ensure(
            result.moved == open,
            format!("{context}: moved={} but wall open={open}", result.moved),
        )?;
        if open {
            let neighbor = before
                .neighbor(*direction)
                .ok_or_else(|| format!("{context}: moved off the board"))?;
            ensure(
                result.to == neighbor && machine.position() == neighbor && !result.bumped,
                format!("{context}: expected a move to {neighbor}, found {result:?}"),
            )?;
            ensure(
                !maze.has_wall(before, *direction),
                format!("{context}: move crossed a wall"),
            )?;
            moves += 1;
        } else {
            ensure(
                result.to == before && machine.position() == before && result.bumped,
                format!("{context}: expected a bump at {before}, found {result:?}"),
            )?;
            bumps += 1;
        }
    }

    ensure(
        bumps == 0,
        format!("{name}: expected an open path with no bumps, found {bumps}"),
    )?;
    ensure(
        machine.position() == goal,
        format!("{name}: ended at {} instead of {goal}", machine.position()),
    )?;
    ensure(
        machine.status() == Status::Solved,
        format!("{name}: expected Solved, found {:?}", machine.status()),
    )?;
    ensure(
        moves == directions.len() as u32,
        format!("{name}: {moves} moves for {} steps", directions.len()),
    )?;
    println!(
        "open     {relative_path:<24} path={path_text:<11} moved={moves} bumped=0 final={} status={:?}",
        machine.position(),
        machine.status()
    );
    Ok(())
}

fn format_optional<T: std::fmt::Display>(value: Option<T>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "-".to_string(),
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let manifest = manifest_argument(args)?;
    let cases = load_cases(&manifest)?;

    println!(
        "{:<20} {:<9} {:<14} {:>6} {:>6} {:>6} {:>8} {:>9}  {:<6} {:<8} final_key",
        "case",
        "reachable",
        "outcome",
        "steps",
        "moves",
        "bumps",
        "timeouts",
        "replayed",
        "final",
        "status"
    );

    let mut total_recorded = 0usize;
    let mut total_skipped = 0usize;
    let mut total_replayed_moves = 0u32;
    let mut total_replayed_bumps = 0u32;

    for case in &cases {
        let name = &case.name;
        let goal_reachable = reachable(&case.maze, case.start, case.goal);

        // Repeated runs must agree on outcome, final state and summary.
        let first = run_case_once(case, goal_reachable);
        let second = run_case_once(case, goal_reachable);
        ensure(
            first == second,
            format!("{name}: repeated runs disagree: {first:?} vs {second:?}"),
        )?;

        match first.outcome {
            Outcome::Solved(summary) => {
                ensure(
                    goal_reachable,
                    format!("{name}: solved although the host search found no path"),
                )?;
                ensure(
                    first.status == Status::Solved,
                    format!("{name}: solved outcome but status {:?}", first.status),
                )?;
                ensure(
                    first.position == case.goal,
                    format!(
                        "{name}: solved at {} instead of goal {}",
                        first.position, case.goal
                    ),
                )?;
                ensure(
                    summary.moves == first.run_moves,
                    format!(
                        "{name}: summary.moves {} differs from run_moves {}",
                        summary.moves, first.run_moves
                    ),
                )?;
                ensure(
                    summary.steps == summary.moves + summary.bumps + summary.timeouts,
                    format!("{name}: summary steps do not add up: {summary:?}"),
                )?;
                ensure(
                    summary.steps <= case.budget,
                    format!(
                        "{name}: solved in {} steps, beyond budget {}",
                        summary.steps, case.budget
                    ),
                )?;
            }
            Outcome::Unreachable => {
                ensure(
                    !goal_reachable,
                    format!("{name}: labeled Unreachable but the host search found a path"),
                )?;
                ensure(
                    first.status == Status::Running,
                    format!("{name}: unreachable outcome but status {:?}", first.status),
                )?;
                ensure(
                    first.position != case.goal,
                    format!("{name}: unreachable outcome but the mouse is on the goal"),
                )?;
            }
            Outcome::BudgetExhausted => {
                ensure(
                    goal_reachable,
                    format!("{name}: labeled BudgetExhausted but the goal is unreachable"),
                )?;
                ensure(
                    first.status == Status::Running,
                    format!("{name}: budget exhausted but status {:?}", first.status),
                )?;
            }
        }

        let replay = replay_case(case)?;
        match first.outcome {
            Outcome::Solved(summary) => {
                ensure(
                    replay.recorded + replay.timeouts_skipped == summary.steps as usize,
                    format!(
                        "{name}: replayed {} steps plus {} skipped timeouts, summary says {}",
                        replay.recorded, replay.timeouts_skipped, summary.steps
                    ),
                )?;
                ensure(
                    replay.moved == summary.moves && replay.bumped == summary.bumps,
                    format!(
                        "{name}: replay moved/bumped {}/{} differs from summary {}/{}",
                        replay.moved, replay.bumped, summary.moves, summary.bumps
                    ),
                )?;
                ensure(
                    replay.timeouts_skipped == summary.timeouts as usize,
                    format!(
                        "{name}: skipped {} timeouts, summary says {}",
                        replay.timeouts_skipped, summary.timeouts
                    ),
                )?;
            }
            Outcome::Unreachable | Outcome::BudgetExhausted => {
                ensure(
                    replay.recorded + replay.timeouts_skipped == case.budget as usize,
                    format!(
                        "{name}: replayed {} steps plus {} skipped timeouts, budget is {}",
                        replay.recorded, replay.timeouts_skipped, case.budget
                    ),
                )?;
            }
        }

        total_recorded += replay.recorded;
        total_skipped += replay.timeouts_skipped;
        total_replayed_moves += replay.moved;
        total_replayed_bumps += replay.bumped;

        let (steps, moves, bumps, timeouts) = match first.outcome {
            Outcome::Solved(summary) => (
                format_optional(Some(summary.steps)),
                format_optional(Some(summary.moves)),
                format_optional(Some(summary.bumps)),
                format_optional(Some(summary.timeouts)),
            ),
            Outcome::Unreachable | Outcome::BudgetExhausted => (
                "-".to_string(),
                "-".to_string(),
                "-".to_string(),
                "-".to_string(),
            ),
        };

        println!(
            "{:<20} {:<9} {:<14} {:>6} {:>6} {:>6} {:>8} {:>9}  {:<6} {:<8} {:032x}",
            name,
            if goal_reachable { "yes" } else { "no" },
            first.outcome.label(),
            steps,
            moves,
            bumps,
            timeouts,
            replay.recorded,
            first.position.to_string(),
            format!("{:?}", first.status),
            first.state_key
        );
    }

    check_blocked_sequence()?;
    check_open_replay("getty_open_path", GETTY, "SSSESEEE")?;
    check_open_replay("video1_open_path", VIDEO1, "SESWSSEEEE")?;

    println!(
        "replay ok: recorded={total_recorded} skipped_timeouts={total_skipped} \
         moved={total_replayed_moves} bumped={total_replayed_bumps} wall_violations=0"
    );
    println!(
        "all checks passed: {} deterministic case(s), blocked sequence, 2 open path(s)",
        cases.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("maze_replay: FAILED: {message}");
            ExitCode::FAILURE
        }
    }
}
