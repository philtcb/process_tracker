use std::process::Command;

#[test]
fn top_with_piped_stdout_fails_cleanly() {
    let out = Command::new(env!("CARGO_BIN_EXE_tw"))
        .arg("top")
        .output()
        .expect("run tw");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "tw: tw top needs a terminal\n"
    );
}
