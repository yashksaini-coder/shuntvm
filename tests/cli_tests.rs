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

/// Runs a piped session and returns the printed lines after the version line.
fn session(input: &str) -> io::Result<Vec<String>> {
    let output = run(input, Stdio::piped())?;
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(!text.contains('\x1b'), "escape code in piped output");
    Ok(text.lines().skip(1).map(String::from).collect())
}

#[test]
fn track_ends_with_the_result() -> io::Result<()> {
    for (input, result) in [
        (":track 2 + 3 * 4\n", "14"),
        (":track 10 / (4 - 4)\n", "Error: division by zero"),
        (":track 2 $ 3\n", "Error: invalid token: '$'"),
    ] {
        assert_eq!(session(input)?.last().map(String::as_str), Some(result));
    }
    Ok(())
}

#[test]
fn track_leaves_variables_and_ans_alone() -> io::Result<()> {
    let lines = session("r = 5\n:track r = 7\nr\n:track 1 + 1\nans\n")?;
    assert!(lines.iter().any(|line| line == "7"));
    assert!(lines
        .iter()
        .any(|line| line.starts_with("Only shown, not saved.")));
    assert_eq!(lines.iter().filter(|line| *line == "5").count(), 3);
    Ok(())
}

#[test]
fn commands_explain_themselves() -> io::Result<()> {
    let usage = "Usage: :track <expression>, for example :track 2 + 3 * 4";
    let commands = "Commands: :track <expression>, :speed <number from 0.25 to 10>";
    assert_eq!(session(":track\n:track  \n")?, [usage, usage]);
    assert_eq!(
        session(":\n:help\n:tracks 1\n")?,
        [commands, commands, commands]
    );
    Ok(())
}

#[test]
fn speed_is_checked_and_remembered() -> io::Result<()> {
    let error = "Error: speed must be a number from 0.25 to 10";
    assert_eq!(
        session(":speed\n:speed 0.25\n:speed 0.2\n:speed 11\n:speed NaN\n:speed fast\n:speed\n")?,
        [
            "Speed: 2",
            "Speed: 0.25",
            error,
            error,
            error,
            error,
            "Speed: 0.25"
        ]
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn unwritable_output_does_not_panic() -> io::Result<()> {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full")?;
    let output = run("1 + 1\n:track 1 + 1\n:track\n:speed 2\n", full.into())?;
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert!(output.status.success());
    Ok(())
}
