use ldlt_theseus::{
    Action, Cell, Direction, Maze, Mode, Status, Theseus, TurnDirection, N_ACTIONS, N_OBS,
};

fn cell(row: u8, col: u8) -> Cell {
    Cell::new(row, col).unwrap()
}

fn open_machine() -> Theseus {
    Theseus::new(Maze::open(), cell(0, 0), cell(4, 4))
}

#[test]
fn first_explore_move_uses_stored_direction() {
    let mut machine = open_machine();
    let result = machine.autopilot_step().unwrap();

    assert!(result.valid);
    assert!(result.moved);
    assert!(!result.bumped);
    assert_eq!(result.from, cell(0, 0));
    assert_eq!(result.to, cell(0, 1));
    assert_eq!(result.direction, Direction::East);
    assert_eq!(machine.position(), cell(0, 1));
    assert_eq!(machine.memory_at(cell(0, 0)), Direction::East);
}

#[test]
fn bump_rotates_memory_without_moving() {
    let mut machine = open_machine();
    let result = machine.apply(Action::Move(Direction::North));

    assert!(result.valid);
    assert!(!result.moved);
    assert!(result.bumped);
    assert_eq!(machine.position(), cell(0, 0));
    assert_eq!(machine.memory_at(cell(0, 0)), Direction::East);
}

#[test]
fn successful_move_records_exit_and_entry() {
    let mut machine = open_machine();
    let result = machine.apply(Action::Move(Direction::East));

    assert!(result.moved);
    assert_eq!(machine.position(), cell(0, 1));
    assert_eq!(machine.memory_at(cell(0, 0)), Direction::East);
    assert_eq!(machine.run_moves(), 1);

    let mut obs = [0.0f32; N_OBS];
    machine.write_observation(&mut obs);
    assert_eq!(obs[167], 1.0); // just_entered
    assert_eq!(obs[160 + Direction::West.index()], 1.0); // entry direction
    assert_eq!(obs[164], 1.0); // entry lock
}

#[test]
fn goal_mode_follows_learned_memory() {
    let text = include_str!("fixtures/video1.maze");
    let maze = Maze::from_ascii(text).unwrap();
    let mut machine = Theseus::new(maze, cell(0, 0), cell(4, 4));

    let explore = machine.run_autopilot(100_000).unwrap();
    assert!(explore > 0);
    let learned = *machine.memory();

    machine.start_goal_run(cell(0, 0));
    assert_eq!(*machine.memory(), learned);
    let goal = machine.run_autopilot(1_000).unwrap();

    assert!(goal > 0);
    assert!(
        goal < explore,
        "goal run {goal} should beat explore run {explore}"
    );
    assert_eq!(machine.status(), Status::Solved);
}

#[test]
fn goal_mode_times_out_and_switches_to_explore() {
    let mut machine = Theseus::new(Maze::open(), cell(0, 0), cell(4, 4));

    // A 2x2 cycle: (0,0)->E, (0,1)->S, (1,1)->W, (1,0)->N.
    machine.set_memory(cell(0, 0), Direction::East);
    machine.set_memory(cell(0, 1), Direction::South);
    machine.set_memory(cell(1, 1), Direction::West);
    machine.set_memory(cell(1, 0), Direction::North);
    machine.start_goal_run(cell(0, 0));

    let mut timed_out = false;
    for _ in 0..64 {
        let result = machine.autopilot_step().unwrap();
        if result.timed_out {
            timed_out = true;
            break;
        }
    }

    assert!(timed_out, "goal mode should abandon a 25-entry cycle");
    assert_eq!(machine.mode(), Mode::Explore);
    assert_eq!(machine.status(), Status::Running);
}

#[test]
fn turn_direction_is_configurable() {
    let mut clockwise = Theseus::with_turn(
        Maze::open(),
        cell(0, 0),
        cell(4, 4),
        TurnDirection::Clockwise,
    );
    let result = clockwise.apply(Action::Move(Direction::North));
    assert!(result.bumped);
    assert_eq!(clockwise.memory_at(cell(0, 0)), Direction::East);

    let mut counter = Theseus::with_turn(
        Maze::open(),
        cell(0, 0),
        cell(4, 4),
        TurnDirection::CounterClockwise,
    );
    let result = counter.apply(Action::Move(Direction::North));
    assert!(result.bumped);
    assert_eq!(counter.memory_at(cell(0, 0)), Direction::West);
}

#[test]
fn action_masks_cover_attempts_and_open_exits() {
    let machine = open_machine();
    let mut mask = [0.0f32; N_ACTIONS];
    let mut open = [0.0f32; N_ACTIONS];

    machine.write_action_mask(&mut mask);
    machine.write_open_mask(&mut open);

    assert_eq!(mask, [1.0; N_ACTIONS]);
    assert_eq!(open, [0.0, 1.0, 1.0, 0.0]);

    let mut solved = Theseus::new(Maze::open(), cell(0, 0), cell(0, 1));
    let result = solved.apply(Action::Move(Direction::East));
    assert!(result.reached_goal);
    assert_eq!(solved.status(), Status::Solved);

    solved.write_action_mask(&mut mask);
    solved.write_open_mask(&mut open);
    assert_eq!(mask, [0.0; N_ACTIONS]);
    assert_eq!(open, [0.0; N_ACTIONS]);
}

#[test]
fn observation_layout_is_stable() {
    let machine = open_machine();
    let mut obs = [0.0f32; N_OBS];
    machine.write_observation(&mut obs);

    assert_eq!(obs.len(), 168);
    assert_eq!(obs[Direction::East.index()], 1.0);
    assert_eq!(obs[100 + Direction::North.index()], 1.0);
    assert_eq!(obs[100 + Direction::West.index()], 1.0);
    assert_eq!(obs[100 + Direction::East.index()], 0.0);
    assert_eq!(obs[100 + Direction::South.index()], 0.0);
    assert_eq!(obs[104 + cell(4, 4).index()], 1.0);
    assert_eq!(obs[129 + cell(0, 0).index()], 1.0);
    assert_eq!(obs[154 + Direction::East.index()], 1.0);
    assert_eq!(obs[158], 1.0);
    assert_eq!(obs[167], 0.0);
}

#[test]
fn state_key_is_deterministic_and_sensitive() {
    let machine = open_machine();
    let clone = machine.clone();
    assert_eq!(machine.state_key(), clone.state_key());

    let mut moved = machine.clone();
    moved.apply(Action::Move(Direction::East));
    assert_ne!(machine.state_key(), moved.state_key());
}

#[test]
fn autopilot_summary_matches_step_count() {
    let text = include_str!("fixtures/video1.maze");
    let maze = Maze::from_ascii(text).unwrap();
    let mut plain = Theseus::new(maze, cell(0, 0), cell(4, 4));
    let mut summary = Theseus::new(maze, cell(0, 0), cell(4, 4));

    let steps = plain.run_autopilot(100_000).unwrap();
    let run = summary.run_autopilot_summary(100_000).unwrap();

    assert_eq!(run.steps, steps);
    assert!(run.moves > 0);
    assert_eq!(run.steps, run.moves + run.bumps + run.timeouts);
}

#[test]
fn manual_placement_preserves_memory_and_sets_heading() {
    let mut machine = open_machine();
    machine.set_memory(cell(2, 2), Direction::West);
    machine.apply(Action::Move(Direction::East));
    machine.place_mouse(cell(2, 2));

    assert_eq!(machine.position(), cell(2, 2));
    assert_eq!(machine.heading(), Direction::West);
    assert_eq!(machine.memory_at(cell(2, 2)), Direction::West);
    assert_eq!(machine.status(), Status::Running);
    assert_eq!(machine.run_moves(), 0);
}

#[test]
fn random_policy_is_deterministic_and_solves_an_open_maze() {
    let mut first = open_machine();
    let mut second = open_machine();

    let a = first.run_random(42, 10_000).unwrap();
    let b = second.run_random(42, 10_000).unwrap();

    assert_eq!(a, b);
    assert!(a.steps > 0);
    assert!(a.moves > 0);
    assert_eq!(first.state_key(), second.state_key());
    assert_eq!(first.status(), Status::Solved);
}

#[test]
fn boundary_walls_cannot_be_removed() {
    let mut maze = Maze::open();
    maze.set_wall(cell(0, 0), Direction::North, false);
    maze.set_wall(cell(0, 0), Direction::West, false);
    assert!(maze.has_wall(cell(0, 0), Direction::North));
    assert!(maze.has_wall(cell(0, 0), Direction::West));

    maze.set_wall(cell(0, 0), Direction::East, true);
    assert!(maze.has_wall(cell(0, 0), Direction::East));
    assert!(maze.has_wall(cell(0, 1), Direction::West));
}

#[test]
fn ascii_parser_sets_boundary_and_rejects_bad_input() {
    let text = include_str!("fixtures/getty.maze");
    let maze = Maze::from_ascii(text).unwrap();

    for index in 0..25u8 {
        let c = Cell::from_index(index).unwrap();
        if c.row() == 0 {
            assert!(maze.has_wall(c, Direction::North));
        }
        if c.row() == 4 {
            assert!(maze.has_wall(c, Direction::South));
        }
        if c.col() == 0 {
            assert!(maze.has_wall(c, Direction::West));
        }
        if c.col() == 4 {
            assert!(maze.has_wall(c, Direction::East));
        }
    }

    assert!(Maze::from_ascii("+--+\n").is_err());
}

fn reachable(maze: &Maze, start: Cell, goal: Cell) -> bool {
    let mut seen = [false; 25];
    let mut stack = [start; 25];
    let mut len = 1;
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

#[test]
fn random_solvable_mazes_are_explored_from_blank_memory() {
    let start = cell(0, 0);
    let goal = cell(4, 4);
    let mut checked = 0;

    for seed in 0..5_000u32 {
        let mut state = seed.wrapping_mul(0x9E37_79B9).wrapping_add(1);
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        let maze = Maze::from_masks(next(), next());
        if !reachable(&maze, start, goal) {
            continue;
        }
        checked += 1;

        let mut machine = Theseus::new(maze, start, goal);
        assert!(
            machine.run_autopilot(100_000).is_some(),
            "seed {seed} did not reach the goal"
        );
    }

    assert!(checked > 100, "only {checked} solvable mazes were sampled");
}
