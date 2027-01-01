use std::fs;
use std::io::{Read, Write};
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
		let path = std::env::temp_dir().join(format!("unisshi-test-{}-{nanos}-{id}", std::process::id()));
		fs::create_dir(&path).unwrap();
		fs::create_dir(path.join("diary")).unwrap();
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

	fn report_path(&self) -> PathBuf {
		let files: Vec<_> = fs::read_dir(self.0.join("diary")).unwrap()
			.map(|entry| entry.unwrap().path())
			.filter(|path| path.extension().is_some_and(|ext| ext == "md"))
			.collect();
		assert_eq!(files.len(), 1);
		files.into_iter().next().unwrap()
	}

	fn report(&self) -> String {
		fs::read_to_string(self.report_path()).unwrap()
	}
}

impl Drop for TestHome {
	fn drop(&mut self) {
		fs::remove_dir_all(&self.0).unwrap();
	}
}

#[test]
fn today_keeps_answers_but_does_not_save_an_empty_thought() {
	let home = TestHome::new();
	fs::write(
		home.0.join("diary/template.json"),
		r#"{"queries":[{"item":"Example","prompt":"Example prompt"}]}"#,
	).unwrap();
	home.run("today", "Synthetic answer\n  \t\n");
	let initial = "## Queries\nExample: Synthetic answer\n\n## Thoughts\n";
	assert_eq!(home.report(), initial);
	home.run("thought", "Later synthetic entry\n");
	let saved = home.report();
	assert!(saved.starts_with(initial));
	assert!(saved.ends_with("]: Later synthetic entry\n"));
}

#[test]
fn appending_blank_thoughts_does_not_change_the_report() {
	let home = TestHome::new();
	home.run("today", "First synthetic entry\n");
	let initial = home.report();
	assert!(initial.ends_with("]: First synthetic entry\n"));

	for blank in ["\n", "  \t\n"] {
		home.run("thought", blank);
		assert_eq!(home.report(), initial);
	}

	home.run("thought", "Second synthetic entry\n");
	let final_report = home.report();
	assert!(final_report.starts_with(&initial));
	assert!(final_report.ends_with("]: Second synthetic entry\n"));
}

#[test]
fn today_reports_failure_when_it_refuses_to_overwrite() {
	let home = TestHome::new();
	home.run("today", "First entry\n");
	let original = home.report();

	let output = Command::new(env!("CARGO_BIN_EXE_unisshi"))
		.arg("today")
		.env_clear()
		.env("HOME", &home.0)
		.output().unwrap();

	assert_eq!(home.report(), original);
	assert!(String::from_utf8_lossy(&output.stderr).contains("--overwrite"));
	assert_eq!(output.status.code(), Some(1));
}

#[test]
fn today_preserves_invalid_utf8_unless_overwrite_is_explicit() {
	let home = TestHome::new();
	home.run("today", "Original synthetic entry\n");
	let path = home.report_path();
	let original = b"\xffexisting report\x00";
	fs::write(&path, original).unwrap();
	let answer = home.0.join("answer");
	fs::write(&answer, "Replacement synthetic entry\n").unwrap();
	let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_unisshi"))
		.args(args)
		.env_clear()
		.env("HOME", &home.0)
		.stdin(fs::File::open(&answer).unwrap())
		.output().unwrap();

	let refused = run(&["today"]);
	assert_eq!(fs::read(&path).unwrap(), original);
	assert_eq!(refused.status.code(), Some(1));
	assert!(refused.stdout.is_empty());
	assert_eq!(refused.stderr, b"A report already exists. --overwrite bypasses this.\n");

	let overwritten = run(&["today", "--overwrite"]);
	assert!(overwritten.status.success(), "{}", String::from_utf8_lossy(&overwritten.stderr));
	assert!(home.report().ends_with("]: Replacement synthetic entry\n"));
}

#[test]
fn today_preserves_a_report_created_while_waiting_for_input() {
	let home = TestHome::new();
	home.run("today", "Original synthetic entry\n");
	let path = home.report_path();
	fs::remove_file(&path).unwrap();

	let mut child = Command::new(env!("CARGO_BIN_EXE_unisshi"))
		.arg("today")
		.env_clear()
		.env("HOME", &home.0)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn().unwrap();
	let mut prompt = [0; b"Any thoughts?\n> ".len()];
	child.stdout.take().unwrap().read_exact(&mut prompt).unwrap();
	assert_eq!(&prompt, b"Any thoughts?\n> ");
	let original = b"Another process wrote this report.\n";
	fs::write(&path, original).unwrap();
	child.stdin.take().unwrap().write_all(b"Replacement synthetic entry\n").unwrap();
	let output = child.wait_with_output().unwrap();
	assert_eq!(fs::read(&path).unwrap(), original);
	assert_eq!(output.status.code(), Some(1));
	assert_eq!(output.stderr, b"A report already exists. --overwrite bypasses this.\n");
}

#[test]
fn duplicate_check_items_warn_without_blocking_today_or_recheck() {
	let home = TestHome::new();
	fs::write(
		home.0.join("diary/template.json"),
		r#"{"checks":[
			{"prompt":"Morning?","item":"Water","expected":true},
			{"prompt":"Evening?","item":" Water ","expected":true}
		]}"#,
	).unwrap();

	let today = home.run("today", "n\ny\n\n");
	assert!(home.report().contains("[ ] Water\n"));
	let recheck = home.run("recheck", "y\n");
	assert!(home.report().contains("All checks covered."));
	for output in [today, recheck] {
		let warning = String::from_utf8_lossy(&output.stderr);
		assert!(warning.contains("duplicate check item \"Water\""), "{warning}");
	}
}

#[test]
fn invalid_templates_do_not_overwrite_todays_report() {
	let home = TestHome::new();
	home.run("today", "Keep this entry\n");
	let original = home.report();
	let answer = home.0.join("answer");
	fs::write(&answer, "\n\n\n").unwrap();

	let cases: &[(&[u8], &str)] = &[
		(br#"{"cheks":[]}"#, "unknown field `cheks`"),
		(
			br#"{"checks":[{"prompt":"A?","item":"A","expected":true,"extra":1}]}"#,
			"unknown field `extra`",
		),
		(
			br#"{"queries":[{"prompt":"B?","item":"B","typo":1}]}"#,
			"unknown field `typo`",
		),
		(br#"{"checks":[],"checks":[]}"#, "duplicate field `checks`"),
		(b"{", "Failed to parse template file"),
		(b"\xff", "Failed to read template file"),
	];
	for &(contents, expected) in cases {
		fs::write(home.0.join("diary/template.json"), contents).unwrap();
		let output = Command::new(env!("CARGO_BIN_EXE_unisshi"))
			.args(["today", "--overwrite"])
			.env_clear()
			.env("HOME", &home.0)
			.stdin(fs::File::open(&answer).unwrap())
			.output().unwrap();
		let error = String::from_utf8_lossy(&output.stderr);
		assert_eq!(output.status.code(), Some(1), "{error}");
		assert!(error.contains(expected), "{error}");
		assert!(output.stdout.is_empty());
		assert_eq!(home.report(), original);
	}
}

#[test]
fn single_word_thoughts_get_a_marker_but_other_thoughts_do_not() {
	let home = TestHome::new();
	home.run("today", "  Synthetic  \n");
	let initial = home.report();
	home.run("thought", "Another\n");
	home.run("thought", "&\n");
	home.run("thought", "Already &\n");
	home.run("thought", "Two\twords\n");
	home.run("thought", "A multi-word entry & note\n");

	let report = home.report();
	assert!(report.starts_with(&initial));
	let lines: Vec<_> = report.lines().skip(1).collect();
	let expected = ["Synthetic &", "Another &", "& &", "Already &", "Two\twords", "A multi-word entry & note"];
	assert_eq!(lines.len(), expected.len());
	for (line, expected) in lines.iter().zip(expected) {
		let entry = line.strip_prefix("[").expect("timestamp format should be unchanged");
		let (timestamp, thought) = entry.split_once("]: ").unwrap();
		assert_eq!(timestamp.len(), 5);
		assert_eq!(&timestamp[2..3], ":");
		assert_eq!(thought, expected);
	}
}

#[test]
fn reference_titles_and_angle_destinations_get_a_marker() {
	let cases = [
		("Something (good)", true),
		("Really \"not\"", true),
		("Copy 'cat'", true),
		("URL  \"Optional Title Here\"", true),
		("Word\t(title)", true),
		(r#"Word "a \"quote\" here""#, true),
		(r"Word (escaped \(title\))", true),
		("<some path>", true),
		("<some path> 'Title here'", true),
		("http://example.com/(a) \"Title\"", true),
		("Word (nested (title))", false),
		("Word \"title\" trailing", false),
		("Word two words", false),
		("Word \"unfinished", false),
		("Word 'one' 'two'", false),
		("bad) \"title\"", true),
		("bad( \"title\"", true),
		("<some <path>", true),
		("<some path> trailing words", false),
		("More words)", true),
		("More words\"", true),
		("More words'", true),
		(r"More words \(escaped title)", true),
		(r"More words \\(escaped title)", true),
		(r#"More words \\"escaped title""#, true),
		(r"More words \\'escaped title'", true),
		(r"<unfinished path \", true),
		("ordinary words", false),
		("A longer thought (good)", false),
	];
	for (thought, needs_marker) in cases {
		let home = TestHome::new();
		home.run("today", &format!("{thought}\n"));
		let suffix = if needs_marker { " &" } else { "" };
		assert!(home.report().ends_with(&format!("]: {thought}{suffix}\n")), "{thought}: {}", home.report());
	}
}

#[test]
fn multiline_reference_titles_are_broken_when_the_thought_is_appended() {
	for (first, second) in [
		("Somelink (Very long", "longer title)"),
		("Somelink \"Very long", "longer title\""),
		("Somelink 'Very long", "longer title'"),
		("Somelink (Very long", r"longer \(escaped title)"),
	] {
		let home = TestHome::new();
		home.run("today", &format!("{first}\n"));
		let initial = home.report();
		home.run("thought", &format!("{second}\n"));
		let report = home.report();
		assert!(report.starts_with(&initial));
		assert!(report.ends_with(&format!("]: {second} &\n")), "{report}");
	}
}
