#![cfg(unix)]

use chrono::{DateTime, Days, FixedOffset, NaiveDate, Timelike, Utc};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_HOME: AtomicU64 = AtomicU64::new(0);

struct TestHome {
    path: PathBuf,
    offset: FixedOffset,
    timezone: String,
}

impl TestHome {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT_HOME.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "unisshi-rewind-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        let hours = 12 - Utc::now().hour() as i32;
        let offset = FixedOffset::east_opt(hours * 3600).unwrap();
        let timezone = format!("UTC{:+}", -hours);
        Self {
            path,
            offset,
            timezone,
        }
    }

    fn now(&self) -> DateTime<FixedOffset> {
        Utc::now().with_timezone(&self.offset)
    }

    fn diary(&self) -> PathBuf {
        self.path.join("diary")
    }

    fn report(&self, date: NaiveDate) -> PathBuf {
        self.diary().join(format!("{}.md", date.format("%Y-%m-%d")))
    }

    fn run(&self, args: &[&str], input: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_unisshi"))
            .args(args)
            .env_clear()
            .env("HOME", &self.path)
            .env("TZ", &self.timezone)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn success(&self, args: &[&str], input: &str) -> Output {
        let output = self.run(args, input);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.path).unwrap();
    }
}

#[test]
fn rewind_routes_all_three_commands_to_the_same_past_report() {
    let home = TestHome::new();
    let today = home.now().date_naive();
    let yesterday = today.checked_sub_days(Days::new(1)).unwrap();
    fs::create_dir(home.diary()).unwrap();
    fs::write(
        home.diary().join("template.json"),
        r#"{"checks":[{"item":"Example","prompt":"Done?","expected":true}]}"#,
    )
    .unwrap();

    home.success(&["--rewind", "1", "today"], "n\nPast synthetic entry\n");
    home.success(&["today"], "y\nCurrent synthetic entry\n");
    let past = home.report(yesterday);
    let current = home.report(today);
    let original_current = fs::read_to_string(&current).unwrap();
    let before = home.now().format("%H:%M").to_string();
    home.success(&["thought", "--rewind", "1"], "Another synthetic entry\n");
    let after = home.now().format("%H:%M").to_string();
    let updated = fs::read_to_string(&past).unwrap();
    assert!(
        updated.contains(&format!("[{before}]: Another synthetic entry\n"))
            || updated.contains(&format!("[{after}]: Another synthetic entry\n"))
    );

    home.success(&["recheck", "--rewind=1"], "y\n");
    let checked = fs::read_to_string(&past).unwrap();
    assert!(checked.starts_with("## Checks\nAll checks covered.\n"));
    assert!(checked.contains("Past synthetic entry"));
    assert!(checked.contains("Another synthetic entry"));
    assert_eq!(fs::read_to_string(&current).unwrap(), original_current);

    let refused = home.run(&["today", "--rewind", "1"], "");
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--overwrite"));
    assert_eq!(fs::read_to_string(&past).unwrap(), checked);
    home.success(
        &["today", "--rewind", "1", "--overwrite"],
        "n\nReplacement entry\n",
    );
    assert!(
        fs::read_to_string(&past)
            .unwrap()
            .contains("Replacement entry")
    );
    assert_eq!(fs::read_to_string(&current).unwrap(), original_current);
}

#[test]
fn negative_rewind_warns_and_zero_is_today() {
    let home = TestHome::new();
    let today = home.now().date_naive();
    let tomorrow = today.checked_add_days(Days::new(1)).unwrap();
    let future = home.success(&["today", "--rewind", "-1"], "Future synthetic entry\n");
    let warning = String::from_utf8_lossy(&future.stderr);
    assert!(warning.contains("Warning:"));
    assert!(warning.contains("future date"));
    assert!(warning.contains(&tomorrow.to_string()));
    assert!(
        fs::read_to_string(home.report(tomorrow))
            .unwrap()
            .contains("Future synthetic entry")
    );
    assert!(!home.report(today).exists());

    let current = home.success(&["today"], "Current synthetic entry\n");
    assert!(current.stderr.is_empty());
    let zero = home.success(&["--rewind", "0", "thought"], "Same report\n");
    assert!(zero.stderr.is_empty());
    let current_report = fs::read_to_string(home.report(today)).unwrap();
    assert!(current_report.contains("Current synthetic entry"));
    assert!(current_report.contains("Same report"));
}

#[test]
fn overwrite_backs_up_only_the_selected_rewind_date() {
    let home = TestHome::new();
    let today = home.now().date_naive();
    fs::create_dir(home.diary()).unwrap();
    fs::write(home.report(today), "current report").unwrap();
    let today_backup = home.diary().join(format!("{today}.md~"));
    fs::write(&today_backup, "current backup").unwrap();

    for (rewind, date) in [
        ("1", today.checked_sub_days(Days::new(1)).unwrap()),
        ("-1", today.checked_add_days(Days::new(1)).unwrap()),
    ] {
        let report = home.report(date);
        let first = home.diary().join(format!("{date}.md~"));
        let second = home.diary().join(format!("{date}.md.1~"));
        fs::write(&report, "selected original").unwrap();
        fs::write(&first, "selected previous backup").unwrap();

        home.success(
            &["today", "--rewind", rewind, "--overwrite"],
            "Replacement entry\n",
        );
        assert_eq!(
            fs::read_to_string(&first).unwrap(),
            "selected previous backup"
        );
        assert_eq!(fs::read_to_string(&second).unwrap(), "selected original");
        assert!(
            fs::read_to_string(&report)
                .unwrap()
                .contains("Replacement entry")
        );
        assert_eq!(
            fs::read_to_string(home.report(today)).unwrap(),
            "current report"
        );
        assert_eq!(fs::read_to_string(&today_backup).unwrap(), "current backup");
    }
}

#[test]
fn out_of_range_rewind_fails_before_creating_the_diary() {
    let home = TestHome::new();
    for rewind in [i64::MIN.to_string(), i64::MAX.to_string()] {
        let output = home.run(&["--rewind", &rewind, "today"], "");
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("outside the supported calendar range")
        );
        assert!(!home.diary().exists());
    }
}
