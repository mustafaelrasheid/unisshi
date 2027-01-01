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
	#[command(subcommand)]
	pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
	#[command(about = "asks you for information about your day.")]
	Today {
		#[arg(long, help = "Back up today's existing report before replacing it")]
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
