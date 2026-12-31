use clap::Args;

use super::format::FormatArg;

#[derive(Debug, Args)]
pub struct ListCommand {
    #[arg(long)]
    pub file: String,

    /// Locate notes in source text read from stdin instead of the file on disk.
    #[arg(long)]
    pub source_stdin: bool,

    #[arg(long, value_enum)]
    pub format: Option<FormatArg>,
}
