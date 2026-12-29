//! Prints whether common file tools move their position in the input file; never fails.
#![cfg(target_os = "macos")]

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const INPUT_BYTES: u64 = 300 * 1024 * 1024;

/// Position and size of the input file in the tool or any process it started.
fn input_in(tool: u32, inode: u64) -> Vec<(i32, u64, u64)> {
    let mut tree = HashSet::from([tool as i32]);
    if let Ok(snap) = tw_platform::snapshot() {
        loop {
            let before = tree.len();
            for p in &snap.procs {
                if tree.contains(&p.ppid) {
                    tree.insert(p.pid);
                }
            }
            if tree.len() == before {
                break;
            }
        }
    }
    tree.into_iter()
        .filter_map(|pid| Some((pid, tw_platform::open_files(pid)?)))
        .flat_map(|(pid, open)| {
            open.reading
                .into_iter()
                .filter(move |f| f.inode == inode)
                .map(move |f| (pid, f.position, f.size))
        })
        .collect()
}

fn describe(seen: &[(i32, u64, u64)]) -> String {
    if seen.is_empty() {
        return "input not open for reading".into();
    }
    seen.iter()
        .map(|(pid, position, size)| format!("pid {pid} at {position} of {size}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn ended(child: &mut Child) -> bool {
    !matches!(child.try_wait(), Ok(None))
}

/// Runs one tool and prints where it is in the input, twice, half a second apart.
fn probe(dir: &Path, inode: u64, command: &[&str]) {
    let name = command.join(" ");
    let spawned = Command::new(command[0])
        .args(&command[1..])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => return println!("{name}: did not start: {e}"),
    };
    let start = Instant::now();
    let mut first = Vec::new();
    while first.is_empty() && !ended(&mut child) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
        first = input_in(child.id(), inode);
    }
    println!("{name}: first: {}", describe(&first));
    std::thread::sleep(Duration::from_millis(500));
    if ended(&mut child) {
        println!("{name}: second: finished");
    } else {
        println!("{name}: second: {}", describe(&input_in(child.id(), inode)));
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(dir.join("out"));
}

/// Writes the random input file and returns its inode.
fn make_input(path: &Path) -> io::Result<u64> {
    let mut random = File::open("/dev/urandom")?.take(INPUT_BYTES);
    let mut input = File::create(path)?;
    io::copy(&mut random, &mut input)?;
    Ok(input.metadata()?.ino())
}

#[test]
#[ignore = "writes about 300 MB; run on CI with --ignored"]
fn which_tools_move_their_position_in_the_input() {
    let dir = std::env::temp_dir().join(format!("tw-probe-{}", std::process::id()));
    let made = std::fs::create_dir_all(&dir).and_then(|()| make_input(&dir.join("in")));
    match made {
        Ok(inode) => {
            for command in [
                &["cp", "in", "out"][..],
                &["gzip", "-c", "in"],
                &["tar", "-cf", "out", "in"],
                &["dd", "if=in", "of=out", "bs=1k"],
                &["rsync", "in", "out"],
            ] {
                probe(&dir, inode, command);
            }
        }
        Err(e) => println!("probe skipped, no input file: {e}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
