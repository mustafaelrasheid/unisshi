mod args;
mod utils;
mod template;

use std::collections::HashSet;
use std::fs::{write, read_to_string, create_dir_all, symlink_metadata, read_dir, hard_link, remove_file, File};
use std::path::Path;
use std::process::exit;
use std::io::{Error as IOError, ErrorKind, Write};
use chrono::{Days, Local, NaiveDate};
use clap::Parser;
use crate::args::{Cli, Commands};
use crate::template::{Template, Check, Query};
use crate::utils::{input, input_y_or_n};

trait ExpectOrExit<T> {
	fn expect_or_exit(self, msg: &str) -> T;
}

impl<T, E: std::fmt::Display> ExpectOrExit<T> for Result<T, E> {
	fn expect_or_exit(self, msg: &str) -> T {
		return match self {
			Ok(val) => val,
			Err(e) => {
				eprintln!("{}: {}", msg,  e);
				exit(1);
			}
		};
	}
}

impl<T> ExpectOrExit<T> for Option<T> {
	fn expect_or_exit(self, msg: &str) -> T {
		return match self {
			Some(val) => val,
			None => {
				eprintln!("{}", msg);
				exit(1);
			}
		};
	}
}

fn handle_checks(checks: Option<&[Check]>, report: &mut String) {
	let checks = if let Some(val) = checks { val } else { return; };
	let mut all_checks_done = true;

	report.push_str("## Checks\n");
	for check in checks {
		if input_y_or_n(&check.prompt, check.expected)
			.expect_or_exit("Failed to get input") != check.expected {
			report.push_str(&format!("[ ] {}\n", check.item));
			all_checks_done = false;
		}
	}
	if all_checks_done {
		report.push_str("All checks covered.\n\n");
	} else {
		report.push_str("\n");
	}
}

fn handle_queries(queries: Option<&[Query]>, report: &mut String) {
	let queries = if let Some(val) = queries { val } else { return; };

	report.push_str("## Queries\n");
	for query in queries {
		report.push_str(
			&format!(
				"{}: {}\n",
				query.item,
				input(&query.prompt)
					.expect_or_exit("Failed to get input")
			)
		);
	}
	report.push_str("\n");
}

fn thought_needs_marker(text: &str) -> bool {
	if !text.contains([' ', '\t']) || (text.starts_with('<') && text.ends_with('\\')) {
		return true;
	}
	let destination = if let Some(open) = match text.chars().last() {
		Some(')') => Some('('),
		Some('"') => Some('"'),
		Some('\'') => Some('\''),
		_ => None,
	} {
		let before_close = &text[..text.len() - 1];
		let Some((index, _)) = before_close.char_indices().rev().find(|&(index, ch)| {
			ch == open && !before_close[..index].ends_with('\\')
		}) else {
			return true;
		};
		before_close[..index].trim_end_matches([' ', '\t'])
	} else {
		text
	};
	return (!destination.is_empty() && !destination.contains([' ', '\t']))
		|| (destination.starts_with('<') && destination.ends_with('>'));
}

fn get_thought() -> Option<String> {
	let text = input("Any thoughts?")
		.expect_or_exit("Failed to get input");
	if text.is_empty() {
		return None;
	}
	let timestamp = Local::now()
		.format("%H:%M")
		.to_string();
	let suffix = if thought_needs_marker(&text) { " &" } else { "" };
	let result = format!("[{}]: {}{}\n", timestamp, text, suffix);

	return Some(result);
}

fn handle_thought(report: &mut String) {
	report.push_str("## Thoughts\n");
	if let Some(thought) = get_thought() {
		report.push_str(&thought);
	}
}

fn get_template(diary_dir: &Path) -> Option<Template> {
	let contents = match read_to_string(diary_dir.join("template.json")) {
		Err(error) if error.kind() == ErrorKind::NotFound => return None,
		result => result.expect_or_exit("Failed to read template file"),
	};
	let template: Option<Template> = serde_json::from_str(&contents)
		.expect_or_exit("Failed to parse template file");
	if let Some(Template { checks: Some(checks), .. }) = &template {
		let mut seen = HashSet::new();
		for check in checks {
			let item = check.item.trim();
			if !seen.insert(item) {
				eprintln!("Warning: duplicate check item {item:?} in template.json");
			}
		}
	}
	template
}

fn get_report(diary_dir: &Path, current_date: &str) -> Result<String, IOError> {
	return read_to_string(
		diary_dir.join(format!("{current_date}.md"))
	);
}

fn write_report(report: &str, diary_dir: &Path, current_date: &str) -> Result<(), IOError> {
	return write(
		diary_dir.join(format!("{current_date}.md")),
		&report
	);
}

fn next_backup_number(diary_dir: &Path, current_date: &str) -> Result<u64, IOError> {
	let first_name = format!("{current_date}.md~");
	let numbered_prefix = format!("{current_date}.md.");
	let mut next = 0;
	for entry in read_dir(diary_dir)? {
		let name = entry?.file_name();
		let Some(name) = name.to_str() else { continue; };
		let number = if name == first_name {
			0
		} else {
			let Some(number) = name.strip_prefix(&numbered_prefix)
				.and_then(|name| name.strip_suffix('~')) else { continue; };
			let Ok(number) = number.parse::<u64>() else { continue; };
			number
		};
		next = next.max(number.checked_add(1)
			.ok_or_else(|| IOError::other("Backup number exhausted"))?);
	}
	return Ok(next);
}

fn backup_report(diary_dir: &Path, current_date: &str) -> Result<(), IOError> {
	let report_path = diary_dir.join(format!("{current_date}.md"));
	match symlink_metadata(&report_path) {
		Ok(metadata) if metadata.is_file() => (),
		Ok(_) => return Err(IOError::new(ErrorKind::InvalidInput, "Report is not a regular file")),
		Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
		Err(error) => return Err(error),
	}
	let mut number = next_backup_number(diary_dir, current_date)?;
	loop {
		let name = if number == 0 {
			format!("{current_date}.md~")
		} else {
			format!("{current_date}.md.{number}~")
		};
		let backup_path = diary_dir.join(name);
		match hard_link(&report_path, &backup_path) {
			Ok(()) => {
				remove_file(&report_path)?;
				println!("Previous report saved to {}", backup_path.display());
				return Ok(());
			},
			Err(error) if error.kind() == ErrorKind::AlreadyExists => {
				number = number.checked_add(1)
					.ok_or_else(|| IOError::other("Backup number exhausted"))?;
			},
			Err(error) => return Err(error),
		}
	}
}

fn refuse_overwrite() -> ! {
	eprintln!("A report already exists. --overwrite bypasses this.");
	exit(1);
}

fn rewound_date(today: NaiveDate, rewind: i64) -> Option<NaiveDate> {
	let days = Days::new(rewind.unsigned_abs());
	if rewind < 0 {
		today.checked_add_days(days)
	} else {
		today.checked_sub_days(days)
	}
}

fn main() {
	let cli = Cli::parse();
	let report_date = rewound_date(Local::now().date_naive(), cli.rewind)
		.expect_or_exit("Rewind selects a date outside the supported calendar range")
		.format("%Y-%m-%d")
		.to_string();
	if cli.rewind < 0 {
		eprintln!("Warning: negative --rewind selects a future date ({report_date}).");
	}
	let diary_dir = dirs::home_dir()
		.expect_or_exit("Unable to determine home directory")
		.join("diary");

	create_dir_all(&diary_dir).expect_or_exit("Failed to initalize diary dir");
	match cli.command {
		Commands::Today { overwrite } => {
			let mut report = String::new();
			let report_path = diary_dir.join(format!("{report_date}.md"));

			if !overwrite {
				match symlink_metadata(&report_path) {
					Ok(_) => refuse_overwrite(),
					Err(error) if error.kind() == ErrorKind::NotFound => (),
					Err(error) => {
						eprintln!("Failed to check the selected day's diary: {error}");
						exit(1);
					}
				}
			}
			let template = get_template(&diary_dir);
			if overwrite {
				backup_report(&diary_dir, &report_date)
					.expect_or_exit("Failed to back up the selected day's diary");
			}
			if let Some(template) = template {
				handle_checks(template.checks.as_deref(), &mut report);
				handle_queries(template.queries.as_deref(), &mut report);
			}
			handle_thought(&mut report);
			let mut file = match File::create_new(&report_path) {
				Err(error) if error.kind() == ErrorKind::AlreadyExists && !overwrite => refuse_overwrite(),
				result => result.expect_or_exit("Failed to write the selected day's diary"),
			};
			file.write_all(report.as_bytes())
				.expect_or_exit("Failed to write the selected day's diary");
		},
		Commands::Thought => {
			let mut report = get_report(&diary_dir, &report_date)
				.expect_or_exit("Unable to find the selected day's report");
			let Some(thought) = get_thought() else {
				println!("No thought to save.");
				return;
			};

			report.push_str(&thought);
			write_report(&report, &diary_dir, &report_date)
				.expect_or_exit("Failed to write the selected day's diary");
		},
		Commands::Recheck { full } => {
			let mut buffer = String::new();
			let template = get_template(&diary_dir)
				.expect_or_exit("No template config was found");
			let template_checks = template.checks
				.expect_or_exit("Template has no checks field");
			let report = get_report(&diary_dir, &report_date)
				.expect_or_exit("Unable to find the selected day's report");
			if !report.starts_with("## Checks") {
				eprintln!("No checks section found in report");
				exit(1);
			}
			let (first, rest) = report.split_once("\n\n")
				.expect_or_exit("Invalid report format: no separator");
			let checks = if full {
				template_checks
			} else {
				first
					.split("\n")
					.filter_map(|line| line.strip_prefix("[ ] "))
					.map(str::trim)
					.map(|check|
						template_checks
							.iter()
							.find(|entry| entry.item.trim() == check)
							.expect_or_exit("Couldn't match report checks to template checks")
							.clone()
					)
					.collect::<Vec<Check>>()
			};

			if checks.is_empty() && !full {
				println!("All checks covered.");
			} else {
				handle_checks(Some(checks.as_ref()), &mut buffer);
				buffer.push_str(rest);
				write_report(&buffer, &diary_dir, &report_date)
					.expect_or_exit("Failed to write the selected day's diary");
			}
		}
	}
}


#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn rewind_uses_calendar_days() {
		let today = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
		assert_eq!(rewound_date(today, 0), Some(today));
		assert_eq!(rewound_date(today, 1), NaiveDate::from_ymd_opt(2024, 2, 29));
		assert_eq!(rewound_date(today, 2), NaiveDate::from_ymd_opt(2024, 2, 28));
		assert_eq!(rewound_date(today, -1), NaiveDate::from_ymd_opt(2024, 3, 2));
		assert_eq!(
			rewound_date(NaiveDate::from_ymd_opt(2024, 12, 31).unwrap(), -1),
			NaiveDate::from_ymd_opt(2025, 1, 1)
		);
	}

	#[test]
	fn rewind_rejects_out_of_range_dates() {
		let today = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
		assert_eq!(rewound_date(today, i64::MIN), None);
		assert_eq!(rewound_date(today, i64::MAX), None);
		assert_eq!(rewound_date(NaiveDate::MIN, 1), None);
		assert_eq!(rewound_date(NaiveDate::MAX, -1), None);
	}
}
