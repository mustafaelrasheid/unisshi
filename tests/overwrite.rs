#![cfg(unix)]

use chrono::Local;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_HOME: AtomicU64 = AtomicU64::new(0);

struct TestHome {
	home: PathBuf,
	date: String,
}

impl TestHome {
	fn new() -> Self {
		let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
		let id = NEXT_HOME.fetch_add(1, Ordering::Relaxed);
		let home = std::env::temp_dir().join(format!("unisshi-overwrite-{}-{nanos}-{id}", std::process::id()));
		fs::create_dir_all(home.join("diary")).unwrap();
		Self { home, date: Local::now().format("%Y-%m-%d").to_string() }
	}

	fn path(&self, suffix: &str) -> PathBuf {
		self.home.join("diary").join(format!("{}.md{suffix}", self.date))
	}

	fn run(&self, overwrite: bool, input: &str) -> Output {
		let mut command = Command::new(env!("CARGO_BIN_EXE_unisshi"));
		command.arg("today");
		if overwrite {
			command.arg("--overwrite");
		}
		let mut child = command.env_clear()
			.env("HOME", &self.home)
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn().unwrap();
		if let Err(error) = child.stdin.take().unwrap().write_all(input.as_bytes()) {
			assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
		}
		child.wait_with_output().unwrap()
	}
}

impl Drop for TestHome {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.home);
	}
}

#[test]
fn overwrite_moves_each_previous_report_to_a_new_backup() {
	let home = TestHome::new();
	fs::write(home.path(""), "original\n").unwrap();
	let output = home.run(true, "first replacement\n");
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	assert_eq!(fs::read_to_string(home.path("~")).unwrap(), "original\n");
	let first = fs::read_to_string(home.path("")).unwrap();
	assert!(first.contains("first replacement"));
	let output = home.run(true, "second replacement\n");
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	assert_eq!(fs::read_to_string(home.path("~")).unwrap(), "original\n");
	assert_eq!(fs::read_to_string(home.path(".1~")).unwrap(), first);
	assert!(fs::read_to_string(home.path("")).unwrap().contains("second replacement"));
}

#[test]
fn overwrite_preserves_numbering_after_gaps() {
	let home = TestHome::new();
	fs::write(home.path(""), "previous").unwrap();
	fs::write(home.path(".4~"), "old backup").unwrap();
	let output = home.run(true, "\n");
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	assert_eq!(fs::read_to_string(home.path(".4~")).unwrap(), "old backup");
	assert_eq!(fs::read_to_string(home.path(".5~")).unwrap(), "previous");
	assert!(!home.path("~").exists());
}

#[test]
fn overwrite_moves_report_before_input_failure() {
	let home = TestHome::new();
	fs::write(home.path(""), "original").unwrap();
	let output = home.run(true, "");
	assert!(!output.status.success());
	assert!(!home.path("").exists());
	assert_eq!(fs::read_to_string(home.path("~")).unwrap(), "original");
}

#[test]
fn no_overwrite_and_invalid_template_do_not_move_existing_report() {
	let home = TestHome::new();
	fs::write(home.path(""), "original").unwrap();
	assert!(!home.run(false, "\n").status.success());
	assert_eq!(fs::read_to_string(home.path("")).unwrap(), "original");
	assert!(!home.path("~").exists());
	fs::write(home.home.join("diary/template.json"), "invalid").unwrap();
	assert!(!home.run(true, "\n").status.success());
	assert_eq!(fs::read_to_string(home.path("")).unwrap(), "original");
	assert!(!home.path("~").exists());
}

#[test]
fn overwrite_without_existing_report_does_not_create_backup() {
	let home = TestHome::new();
	let output = home.run(true, "\n");
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	assert!(home.path("").is_file());
	assert!(!home.path("~").exists());
}

#[test]
fn overwrite_does_not_follow_a_symlink_report() {
	let home = TestHome::new();
	let target = home.home.join("target");
	fs::write(&target, "original target").unwrap();
	std::os::unix::fs::symlink(&target, home.path("")).unwrap();
	let output = home.run(true, "\n");
	assert!(!output.status.success());
	assert_eq!(fs::read_to_string(&target).unwrap(), "original target");
	assert!(fs::symlink_metadata(home.path("")).unwrap().file_type().is_symlink());
	assert!(!home.path("~").exists());
}

#[test]
fn backup_preserves_invalid_utf8_report_bytes() {
	let home = TestHome::new();
	let original = b"\xff previous report \x00";
	fs::write(home.path(""), original).unwrap();
	let output = home.run(true, "\n");
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	assert_eq!(fs::read(home.path("~")).unwrap(), original);
}

#[test]
fn overwrite_backs_up_before_prompt_and_preserves_a_newly_created_report() {
	let home = TestHome::new();
	fs::write(home.path(""), "previous report").unwrap();
	let mut child = Command::new(env!("CARGO_BIN_EXE_unisshi"))
		.args(["today", "--overwrite"])
		.env_clear()
		.env("HOME", &home.home)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn().unwrap();
	let mut stdout = BufReader::new(child.stdout.take().unwrap());
	let mut line = String::new();
	stdout.read_line(&mut line).unwrap();
	assert!(line.starts_with("Previous report saved to "));
	line.clear();
	stdout.read_line(&mut line).unwrap();
	assert_eq!(line, "Any thoughts?\n");
	assert!(!home.path("").exists());
	assert_eq!(fs::read_to_string(home.path("~")).unwrap(), "previous report");
	fs::write(home.path(""), "new report from another invocation").unwrap();
	child.stdin.take().unwrap().write_all(b"replacement\n").unwrap();
	let output = child.wait_with_output().unwrap();
	assert!(!output.status.success());
	assert_eq!(fs::read_to_string(home.path("")).unwrap(), "new report from another invocation");
	assert_eq!(fs::read_to_string(home.path("~")).unwrap(), "previous report");
}
