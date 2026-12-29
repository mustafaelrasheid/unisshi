use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_HOME: AtomicU64 = AtomicU64::new(0);

struct TestHome(PathBuf);

impl TestHome {
	fn new() -> Self {
		let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
		let id = NEXT_HOME.fetch_add(1, Ordering::Relaxed);
		let path = std::env::temp_dir().join(format!("unisshi-binary-{}-{nanos}-{id}", std::process::id()));
		fs::create_dir(&path).unwrap();
		fs::create_dir(path.join("diary")).unwrap();
		fs::write(path.join("diary/template.json"), r#"{"checks":[
			{"prompt":"First?","item":"First","expected":true},
			{"prompt":"Second?","item":"Second","expected":false}
		]}"#).unwrap();
		Self(path)
	}

	fn run(&self, command: &str, input: &str) -> std::process::Output {
		let mut child = Command::new(env!("CARGO_BIN_EXE_unisshi"))
			.arg(command)
			.env_clear()
			.env("HOME", &self.0)
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn().unwrap();
		child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
		let output = child.wait_with_output().unwrap();
		assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
		output
	}

	fn report(&self) -> String {
		let files: Vec<_> = fs::read_dir(self.0.join("diary")).unwrap()
			.map(|entry| entry.unwrap().path())
			.filter(|path| path.extension().is_some_and(|ext| ext == "md"))
			.collect();
		assert_eq!(files.len(), 1);
		fs::read_to_string(&files[0]).unwrap()
	}
}

impl Drop for TestHome {
	fn drop(&mut self) {
		fs::remove_dir_all(&self.0).unwrap();
	}
}

#[test]
fn binary_checks_accept_full_words_and_existing_defaults() {
	for (yes, no) in [("yes", "no"), ("YES", "NO"), ("  yEs\t", " No "), ("y", "N"), ("", ""), ("D", "d")] {
		let home = TestHome::new();
		let output = home.run("today", &format!("{yes}\n{no}\n\n"));
		assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
		assert!(home.report().contains("All checks covered."));
	}
}

#[test]
fn binary_checks_reject_invalid_words_and_accept_full_words_on_recheck() {
	let home = TestHome::new();
	let output = home.run("today", "Maybe\nno\nyes\n\n");
	assert_eq!(String::from_utf8_lossy(&output.stderr), "Maybe is incorrectly formatted\n");
	assert!(home.report().contains("[ ] First\n[ ] Second\n"));
	let output = home.run("recheck", "YeS\nNo\n");
	assert!(output.stderr.is_empty());
	assert!(home.report().contains("All checks covered."));
}
