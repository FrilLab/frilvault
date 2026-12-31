use clap::{Args, ValueEnum};

use super::format::FormatArg;

#[derive(Debug, Args)]
pub struct AddCommand {
    #[arg(long)]
    pub file: String,

    #[arg(long, conflicts_with = "symbol")]
    pub line: Option<u32>,

    #[arg(long, requires = "line")]
    pub column: Option<u32>,

    /// Text of the anchored line, when it differs from the file on disk.
    #[arg(long, requires = "line", allow_hyphen_values = true)]
    pub line_text: Option<String>,

    /// Nearest non-blank line above the anchored line.
    #[arg(long, requires = "line_text", allow_hyphen_values = true)]
    pub line_before: Option<String>,

    /// Nearest non-blank line below the anchored line.
    #[arg(long, requires = "line_text", allow_hyphen_values = true)]
    pub line_after: Option<String>,

    #[arg(long, conflicts_with = "line")]
    pub symbol: Option<String>,

    #[arg(long, requires = "symbol", default_value = "unknown")]
    pub kind: SymbolKindArg,

    #[arg(long, allow_hyphen_values = true)]
    pub signature: Option<String>,

    #[arg(long)]
    pub line_hint: Option<u32>,

    #[arg(long, allow_hyphen_values = true)]
    pub content: String,

    #[arg(long = "tag", allow_hyphen_values = true)]
    pub tags: Vec<String>,

    #[arg(long, value_enum)]
    pub format: Option<FormatArg>,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum SymbolKindArg {
    Function,
    Struct,
    Enum,
    Trait,
    Impl,
    Method,
    Unknown,
}
