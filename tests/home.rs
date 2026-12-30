#![cfg(unix)]

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStringExt;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn diary_paths_support_non_utf8_home_directory() {
	let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
	let mut name = format!("unisshi-home-{}-{nonce}-", std::process::id()).into_bytes();
	name.push(0xff);
	let home = std::env::temp_dir().join(OsString::from_vec(name));
	fs::create_dir_all(home.join("diary")).unwrap();
	fs::write(home.join("diary/template.json"), r#"{"checks":[{"prompt":"Done?","item":"Done","expected":true}]}"#).unwrap();
	let run = |command: &str, input: &str| {
		let mut child = Command::new(env!("CARGO_BIN_EXE_unisshi"))
			.arg(command)
			.env_clear()
			.env("HOME", &home)
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn().unwrap();
		child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
		child.wait_with_output().unwrap()
	};
	let today = run("today", "no\n\n");
	assert!(today.status.success(), "{}", String::from_utf8_lossy(&today.stderr));
	let recheck = run("recheck", "yes\n");
	assert!(recheck.status.success(), "{}", String::from_utf8_lossy(&recheck.stderr));
	let files: Vec<_> = fs::read_dir(home.join("diary")).unwrap()
		.map(|entry| entry.unwrap().path())
		.filter(|path| path.extension().is_some_and(|ext| ext == "md"))
		.collect();
	assert_eq!(files.len(), 1);
	assert!(fs::read_to_string(&files[0]).unwrap().contains("All checks covered."));
	fs::remove_dir_all(home).unwrap();
}
