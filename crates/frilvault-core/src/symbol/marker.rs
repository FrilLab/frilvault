use crate::{SymbolAnchor, SymbolKind};

pub fn symbol_marker(symbol: &SymbolAnchor) -> String {
    if let Some(signature) = &symbol.signature {
        return signature.clone();
    }

    symbol_marker_for_name(&symbol.name, symbol.kind)
}

pub fn symbol_marker_for_name(name: &str, kind: SymbolKind) -> String {
    match kind {
        SymbolKind::Struct => format!("struct {name}"),
        SymbolKind::Enum => format!("enum {name}"),
        SymbolKind::Trait => format!("trait {name}"),
        SymbolKind::Function | SymbolKind::Method => format!("fn {name}"),
        SymbolKind::Impl => format!("impl {name}"),
        SymbolKind::Unknown => name.to_string(),
    }
}

/// Declaration spellings to try when a stored signature no longer matches.
pub(crate) fn declaration_markers(name: &str, kind: SymbolKind) -> Vec<String> {
    let keywords: &[&str] = match kind {
        SymbolKind::Function | SymbolKind::Method => &["fn", "function", "def", "func", "fun"],
        SymbolKind::Struct => &["struct", "class", "record", "type"],
        SymbolKind::Enum => &["enum"],
        SymbolKind::Trait => &["trait", "interface", "protocol", "type"],
        SymbolKind::Impl => &["impl"],
        SymbolKind::Unknown => &["const", "static", "let", "var", "type", "mod"],
    };

    keywords
        .iter()
        .map(|keyword| format!("{keyword} {name}"))
        .collect()
}
