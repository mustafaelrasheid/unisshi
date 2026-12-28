mod args;
mod utils;
mod template;

use std::fs::{write, read_to_string, create_dir_all};
use std::env::var;
use std::process::exit;
use std::io::Error as IOError;
use chrono::Local;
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

fn delimited_end(text: &str, open: char, close: char) -> Option<usize> {
	let mut chars = text.char_indices().peekable();
	if chars.next()?.1 != open {
		return None;
	}

	while let Some((index, ch)) = chars.next() {
		if ch == '\\' && chars.peek().is_some_and(|(_, next)| next.is_ascii_punctuation()) {
			chars.next();
		} else if ch == close {
			return Some(index + ch.len_utf8());
		} else if ch == open {
			return None;
		}
	}
	return None;
}

fn reference_destination_end(text: &str) -> Option<usize> {
	if text.starts_with('<') {
		return delimited_end(text, '<', '>');
	}
	let mut chars = text.char_indices().peekable();
	let mut depth = 0;
	while let Some((index, ch)) = chars.next() {
		if ch.is_whitespace() {
			return (depth == 0 && index > 0).then_some(index);
		}
		if ch.is_ascii_control() {
			return None;
		}
		if ch == '\\' && chars.peek().is_some_and(|(_, next)| next.is_ascii_punctuation()) {
			chars.next();
		} else if ch == '(' {
			depth += 1;
		} else if ch == ')' {
			if depth == 0 {
				return None;
			}
			depth -= 1;
		}
	}
	return (depth == 0).then_some(text.len());
}

fn thought_needs_marker(text: &str) -> bool {
	if text.split_whitespace().count() == 1 {
		return true;
	}
	let Some(end) = reference_destination_end(text) else {
		return false;
	};
	let rest = &text[end..];
	if rest.is_empty() {
		return true;
	}
	if !rest.starts_with(char::is_whitespace) {
		return false;
	}
	let title = rest.trim();
	let (open, close) = match title.chars().next() {
		Some('"') => ('"', '"'),
		Some('\'') => ('\'', '\''),
		Some('(') => ('(', ')'),
		_ => return false,
	};
	return delimited_end(title, open, close) == Some(title.len());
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

fn get_template(diary_dir: &str) -> Option<Template> {
	if let Ok(val) = &read_to_string(
		&format!("{}/template.json", diary_dir)
	) {
		return serde_json::from_value(
			serde_json::from_str(val)
				.expect_or_exit("Failed to parse template file due to {}")
		).expect_or_exit("Failed to use template file due to {}");
	} else {
		return None;
	};
}

fn get_report(diary_dir: &str, current_date: &str) -> Result<String, IOError> {
	return read_to_string(
		&format!("{}/{}.md", &diary_dir, &current_date)
	);
}

fn write_report(report: &str, diary_dir: &str, current_date: &str) -> Result<(), IOError> {
	return write(
		&format!("{}/{}.md", &diary_dir, &current_date),
		&report
	);
}

fn main() {
	let cli = Cli::parse();
	let diary_dir = format!(
		"{}/diary",
		var("HOME").expect("No HOME dir was set")
	);
	let current_date = Local::now()
		.format("%Y-%m-%d")
		.to_string();

	create_dir_all(&diary_dir).expect_or_exit("Failed to initalize diary dir");
	match cli.command {
		Commands::Today { overwrite } => {
			let mut report = String::new();

			if !get_report(&diary_dir, &current_date).ok().is_none() && !overwrite {
				eprintln!("A report already exists. --overwrite bypasses this.");
				exit(1);
			}
			if let Some(template) = get_template(&diary_dir) {
				handle_checks(template.checks.as_deref(), &mut report);
				handle_queries(template.queries.as_deref(), &mut report);
			}
			handle_thought(&mut report);
			write_report(&report, &diary_dir, &current_date)
				.expect_or_exit("Failed to write today's diary");
		},
		Commands::Thought => {
			let mut report = get_report(&diary_dir, &current_date)
				.expect_or_exit("Unable to find today's report");
			let Some(thought) = get_thought() else {
				println!("No thought to save.");
				return;
			};

			report.push_str(&thought);
			write_report(&report, &diary_dir, &current_date)
				.expect_or_exit("Failed to write today's diary");
		},
		Commands::Recheck => {
			let mut buffer = String::new();
			let template = get_template(&diary_dir)
				.expect_or_exit("No template config was found");
			let template_checks = template.checks
				.expect_or_exit("Template has no checks field");
			let report = get_report(&diary_dir, &current_date)
				.expect_or_exit("Unable to find today's report");
			if !report.starts_with("## Checks") {
				eprintln!("No checks section found in report");
				exit(1);
			}
			let (first, rest) = report.split_once("\n\n")
				.expect_or_exit("Invalid report format: no separator");
			let checks = first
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
				.collect::<Vec<Check>>();

			if checks.is_empty() {
				println!("All checks covered.");
			} else {
				handle_checks(Some(checks.as_ref()), &mut buffer);
				buffer.push_str(rest);
				write_report(&buffer, &diary_dir, &current_date)
					.expect_or_exit("Failed to write today's diary");
			}
		}
	}
}
