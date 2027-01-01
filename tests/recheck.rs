use std::fs;
use std::process::{self, Command};

#[test]
fn recheck_ignores_surrounding_whitespace_in_both_items() {
	let home = std::env::temp_dir().join(format!("unisshi-recheck-{}", process::id()));
	fs::create_dir(&home).unwrap();
	let diary = home.join("diary");
	fs::create_dir(&diary).unwrap();
	fs::write(
		diary.join("template.json"),
		r#"{"checks":[{"item":"  Drink water  ","expected":true,"prompt":"Hydrated?"}]}"#,
	)
	.unwrap();

	let today = chrono::Local::now().format("%Y-%m-%d");
	let report = diary.join(format!("{today}.md"));
	fs::write(
		&report,
		"## Checks\n[ ] \tDrink water \n\n## Thoughts\nKeep me.\n",
	)
	.unwrap();
	let answer = home.join("answer");
	fs::write(&answer, "y\n").unwrap();

	let output = Command::new(env!("CARGO_BIN_EXE_unisshi"))
		.env("HOME", &home)
		.arg("recheck")
		.stdin(fs::File::open(answer).unwrap())
		.output()
		.unwrap();
	let updated = fs::read_to_string(report).unwrap();
	fs::remove_dir_all(home).unwrap();

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(
		updated,
		"## Checks\nAll checks covered.\n\n## Thoughts\nKeep me.\n"
	);
}

#[test]
fn full_recheck_revisits_completed_checks_and_preserves_other_sections() {
	let home = std::env::temp_dir().join(format!("unisshi-recheck-full-{}", process::id()));
	fs::create_dir(&home).unwrap();
	let diary = home.join("diary");
	fs::create_dir(&diary).unwrap();
	fs::write(
		diary.join("template.json"),
		r#"{"checks":[{"item":"Water","expected":true,"prompt":"Hydrated?"},{"item":"Late","expected":false,"prompt":"Stayed up?"}]}"#,
	)
	.unwrap();
	let today = chrono::Local::now().format("%Y-%m-%d");
	let report = diary.join(format!("{today}.md"));
	let initial = "## Checks\n[ ] Late\n\n## Queries\nMood: good\n\n## Thoughts\nKeep me.\n";
	let tail = "## Queries\nMood: good\n\n## Thoughts\nKeep me.\n";
	let answer = home.join("answer");
	let cases = [
		(false, initial, "n\n", format!("## Checks\nAll checks covered.\n\n{tail}"), true),
		(true, initial, "n\ny\n", format!("## Checks\n[ ] Water\n[ ] Late\n\n{tail}"), true),
		(true, "## Checks\nAll checks covered.\n\n## Thoughts\nKeep me.\n", "y\nn\n", "## Checks\nAll checks covered.\n\n## Thoughts\nKeep me.\n".to_string(), true),
		(true, initial, "y\n", initial.to_string(), false),
	];
	let outputs = cases.iter().map(|(full, report_contents, answers, _, _)| {
		fs::write(&report, report_contents).unwrap();
		fs::write(&answer, answers).unwrap();
		let mut command = Command::new(env!("CARGO_BIN_EXE_unisshi"));
		command.env("HOME", &home).arg("recheck");
		if *full {
			command.arg("--full");
		}
		let output = command.stdin(fs::File::open(&answer).unwrap()).output().unwrap();
		(output, fs::read_to_string(&report).unwrap())
	}).collect::<Vec<_>>();
	fs::remove_dir_all(home).unwrap();
	for ((full, _, _, expected, success), (output, updated)) in cases.iter().zip(outputs) {
		assert_eq!(output.status.success(), *success, "{}", String::from_utf8_lossy(&output.stderr));
		assert_eq!(updated, *expected);
		let stdout = String::from_utf8_lossy(&output.stdout);
		assert_eq!(stdout.contains("Hydrated?"), *full);
		assert!(stdout.contains("Stayed up?"));
	}
}

#[test]
fn full_recheck_clears_missed_checks_removed_from_the_template() {
	let home = std::env::temp_dir().join(format!("unisshi-recheck-removed-{}", process::id()));
	let diary = home.join("diary");
	fs::create_dir_all(&diary).unwrap();
	fs::write(diary.join("template.json"), r#"{"checks":[]}"#).unwrap();
	let today = chrono::Local::now().format("%Y-%m-%d");
	let report = diary.join(format!("{today}.md"));
	fs::write(&report, "## Checks\n[ ] Old\n\n## Thoughts\nKeep me.\n").unwrap();
	let output = Command::new(env!("CARGO_BIN_EXE_unisshi"))
		.env("HOME", &home)
		.args(["recheck", "--full"])
		.stdin(process::Stdio::null())
		.output()
		.unwrap();
	let updated = fs::read_to_string(&report).unwrap();
	fs::remove_dir_all(home).unwrap();
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	assert_eq!(updated, "## Checks\nAll checks covered.\n\n## Thoughts\nKeep me.\n");
}
