//! Runs the host-side replay harness as part of `cargo test`.

#[path = "../examples/maze_replay.rs"]
#[allow(dead_code)]
mod maze_replay;

#[test]
fn example_cases_are_deterministic_and_replay_cleanly() {
    maze_replay::run(&[]).expect("maze_replay example checks should pass");
}

#[test]
fn example_rejects_unknown_arguments() {
    assert!(maze_replay::run(&["--bogus".to_string()]).is_err());
}

#[test]
fn example_rejects_a_missing_manifest() {
    let missing = "/nonexistent/ldlt-theseus/cases.txt".to_string();
    assert!(maze_replay::run(&[missing]).is_err());
}
