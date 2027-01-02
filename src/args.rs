use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "unisshi")]
#[command(version)]
#[command(author = "mustafaelrasheid")]
#[command(
	about = "A personal diary and logging cli app.",
	long_about = None
)]
pub struct Cli {
	#[arg(long, global = true, default_value_t = 0, allow_negative_numbers = true,
		help = "Select a report days back (0: today, 1: yesterday, negative: future)")]
	pub rewind: i64,
	#[command(subcommand)]
	pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
	#[command(about = "asks you for information about your day.")]
	Today {
		#[arg(long, help = "Back up the selected day's existing report before replacing it")]
		overwrite: bool
	},
	#[command(about = "asks you for your current thought and adds it to your day report.")]
	Thought,
	#[command(about = "asks you the checks you missed.")]
	Recheck {
		#[arg(long, help = "Revisit all template checks, including completed checks")]
		full: bool
	},
}
