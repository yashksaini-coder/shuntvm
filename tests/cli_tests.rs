//! Tests that run the compiled `shuntvm` command the way a shell would.

use std::io::{self, Write};
use std::process::{Command, Output, Stdio};

fn run(input: &str, stdout: Stdio) -> io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_shuntvm"))
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
    }
    child.wait_with_output()
}

#[test]
fn piped_session_prints_version_and_results_without_prompts() -> io::Result<()> {
    let output = run("r = 5\nr ^ 2\n10 / 0\nquit\n", Stdio::piped())?;
    let expected = format!(
        "shuntvm v{} — Type 'exit' or 'quit' to leave.\n5\n25\nError: division by zero\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    assert!(output.status.success());
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn unwritable_output_does_not_panic() -> io::Result<()> {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full")?;
    let output = run("1 + 1\n", full.into())?;
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert!(output.status.success());
    Ok(())
}
