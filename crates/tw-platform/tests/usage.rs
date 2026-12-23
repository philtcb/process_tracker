#![cfg(target_os = "macos")]

use std::time::{Duration, Instant};

// Alone in its own test binary so no other test adds to this process's CPU time.
#[test]
fn own_cpu_time_grows_by_about_the_time_burned() {
    let pid = std::process::id() as i32;
    let before = tw_platform::usage(pid).expect("own usage");
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(50) {
        std::hint::black_box(0);
    }
    let wall = start.elapsed().as_nanos() as u64;
    let after = tw_platform::usage(pid).expect("own usage");
    let burned = after.cpu_ns - before.cpu_ns;
    assert!(
        burned > wall / 2 && burned < wall * 2,
        "{burned} ns of CPU in {wall} ns"
    );
}
