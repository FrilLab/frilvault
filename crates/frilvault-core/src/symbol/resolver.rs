use crate::{ResolvedSymbol, SymbolAnchor, SymbolKind};

use super::marker::{declaration_markers, symbol_marker_for_name};

/// Resolves symbol anchors to current line/column positions in source text.
///
/// Resolution is text-based. The stored signature is tried first; when it no longer
/// matches, the declaration is looked up by the part of the signature that names the
/// symbol and then by common declaration keywords.
pub struct SymbolResolver;

impl SymbolResolver {
    pub fn resolve(anchor: &SymbolAnchor, content: &str) -> Option<ResolvedSymbol> {
        let name = anchor.name.trim();
        let hint = anchor.line_hint;
        let signature = anchor
            .signature
            .as_deref()
            .map(str::trim)
            .filter(|signature| !signature.is_empty());
        // Editors can report a doc comment or attribute as the first line of a symbol.
        // Such a signature does not identify the symbol, so it is only a last resort.
        let name_start =
            signature.and_then(|signature| find_token(signature, name).map(|at| (signature, at)));

        if let Some((signature, name_start)) = name_start {
            let exact = pick_best_candidate(find_marker_positions(content, signature), hint);
            if exact.is_some() {
                return exact;
            }

            let by_name = find_edited_declaration(content, signature, name, name_start, hint);
            if by_name.is_some() {
                return by_name;
            }
        }

        let by_keyword = declaration_markers(name, anchor.kind)
            .iter()
            .find_map(|marker| pick_best_candidate(find_declarations(content, marker), hint));
        if by_keyword.is_some() {
            return by_keyword;
        }

        if let (Some(signature), None) = (signature, name_start) {
            let exact = pick_best_candidate(find_marker_positions(content, signature), hint);
            if exact.is_some() {
                return exact;
            }
        }

        match anchor.kind {
            SymbolKind::Unknown => pick_best_candidate(find_declarations(content, name), hint),
            _ => None,
        }
    }

    pub fn find_by_name(name: &str, kind: SymbolKind, content: &str) -> Option<ResolvedSymbol> {
        let marker = symbol_marker_for_name(name, kind);
        pick_best_candidate(find_marker_positions(content, &marker), None)
    }
}

/// Finds a declaration whose parameters, modifiers, or return type were edited.
fn find_edited_declaration(
    content: &str,
    signature: &str,
    name: &str,
    name_start: usize,
    line_hint: Option<u32>,
) -> Option<ResolvedSymbol> {
    let name_end = name_start + name.len();
    let prefix = signature[..name_start].trim_end();

    if prefix.is_empty() {
        // `name(...) {` looks like a call, so accept it only when it is unambiguous.
        let next = signature[name_end..].trim_start().chars().next();
        let last = signature.chars().next_back();
        let mut candidates = find_declarations(content, name)
            .into_iter()
            .filter(|found| {
                let line = content
                    .lines()
                    .nth(found.line as usize - 1)
                    .unwrap_or_default()
                    .trim();
                line.strip_prefix(name)
                    .is_some_and(|rest| rest.trim_start().chars().next() == next)
                    && line.chars().next_back() == last
            });
        return match (candidates.next(), candidates.next()) {
            (Some(found), None) => Some(found),
            _ => None,
        };
    }

    let head = &signature[..name_end];
    let by_head = pick_best_candidate(find_declarations(content, head), line_hint);
    if by_head.is_some() {
        return by_head;
    }

    let keyword = prefix.split_whitespace().next_back()?;
    keyword
        .chars()
        .all(|character| character.is_alphanumeric() || character == '_')
        .then(|| find_declarations(content, &format!("{keyword} {name}")))
        .and_then(|candidates| pick_best_candidate(candidates, line_hint))
}

/// Finds `marker` in code, skipping lines that are only comments.
fn find_declarations(content: &str, marker: &str) -> Vec<ResolvedSymbol> {
    let mut candidates = find_marker_positions(content, marker);
    candidates.retain(|found| {
        let line = content
            .lines()
            .nth(found.line as usize - 1)
            .unwrap_or_default()
            .trim_start();
        !["//", "/*", "* ", "# "]
            .iter()
            .any(|comment| line.starts_with(comment))
    });
    candidates
}

fn find_marker_positions(content: &str, marker: &str) -> Vec<ResolvedSymbol> {
    let marker = marker.trim();

    (1u32..)
        .zip(content.lines())
        .filter_map(|(number, line)| {
            let start = find_token(line, marker)?;

            Some(ResolvedSymbol {
                line: number,
                // Editors count UTF-16 code units.
                column: line[..start].encode_utf16().count() as u32 + 1,
            })
        })
        .collect()
}

/// Finds `token` where it is not part of a longer identifier.
fn find_token(text: &str, token: &str) -> Option<usize> {
    let is_identifier =
        |character: char| character.is_alphanumeric() || matches!(character, '_' | '$');
    let starts_identifier = token.chars().next().is_some_and(is_identifier);
    let ends_identifier = token.chars().next_back().is_some_and(is_identifier);

    if token.is_empty() {
        return None;
    }

    text.match_indices(token)
        .map(|(start, _)| start)
        .find(|&start| {
            let before = text[..start].chars().next_back();
            let after = text[start + token.len()..].chars().next();

            !(starts_identifier && before.is_some_and(is_identifier)
                || ends_identifier && after.is_some_and(is_identifier))
        })
}

fn pick_best_candidate(
    candidates: Vec<ResolvedSymbol>,
    line_hint: Option<u32>,
) -> Option<ResolvedSymbol> {
    if candidates.is_empty() {
        return None;
    }

    match line_hint {
        Some(hint) => candidates
            .into_iter()
            .min_by_key(|candidate| candidate.line.abs_diff(hint)),
        None => candidates.into_iter().next(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SymbolAnchor;

    #[test]
    fn resolve_uses_signature_marker() {
        let anchor = SymbolAnchor {
            name: "main".to_string(),
            kind: SymbolKind::Function,
            signature: Some("fn main()".to_string()),
            line_hint: None,
        };

        let content = "fn helper() {}\n\nfn main() {\n}\n";

        let resolved = SymbolResolver::resolve(&anchor, content).unwrap();

        assert_eq!(resolved.line, 3);
    }

    #[test]
    fn resolve_prefers_line_hint_when_multiple_matches() {
        let anchor = SymbolAnchor {
            name: "process".to_string(),
            kind: SymbolKind::Function,
            signature: Some("fn process()".to_string()),
            line_hint: Some(5),
        };

        let content = "fn process() {}\n\nfn other() {}\n\nfn process() {}\n";

        let resolved = SymbolResolver::resolve(&anchor, content).unwrap();

        assert_eq!(resolved.line, 5);
    }

    #[test]
    fn find_by_name_locates_symbol() {
        let content = "struct UserService {\n    id: u64,\n}\n";

        let resolved =
            SymbolResolver::find_by_name("UserService", SymbolKind::Struct, content).unwrap();

        assert_eq!(resolved.line, 1);
    }

    fn resolved_line(anchor: (&str, SymbolKind, Option<&str>, u32), content: &str) -> Option<u32> {
        let (name, kind, signature, line_hint) = anchor;
        SymbolResolver::resolve(
            &SymbolAnchor {
                name: name.to_string(),
                kind,
                signature: signature.map(str::to_string),
                line_hint: Some(line_hint),
            },
            content,
        )
        .map(|resolved| resolved.line)
    }

    #[test]
    fn resolve_does_not_match_a_longer_name() {
        let content = "fn process_all() {}\nfn reprocess() {}\nfn process(x: u8) {}\n";
        let anchor = ("process", SymbolKind::Function, None, 1);

        assert_eq!(resolved_line(anchor, content), Some(3));
    }

    #[test]
    fn resolve_survives_signature_edits_in_several_languages() {
        for (name, kind, signature, edited) in [
            (
                "load",
                SymbolKind::Function,
                "export function load(id: number) {",
                "export function load(id: number, force: boolean) {",
            ),
            (
                "load",
                SymbolKind::Function,
                "function load() {",
                "export async function load() {",
            ),
            (
                "load",
                SymbolKind::Function,
                "def load(self):",
                "def load(self, force=False):",
            ),
            (
                "Load",
                SymbolKind::Method,
                "func (s *Store) Load() error {",
                "func (s *Store) Load(id int) error {",
            ),
            (
                "load",
                SymbolKind::Method,
                "load(id: number) {",
                "load(id: number, force: boolean) {",
            ),
            (
                "Store",
                SymbolKind::Struct,
                "class Store {",
                "class Store extends Base {",
            ),
            (
                "LIMIT",
                SymbolKind::Unknown,
                "const LIMIT = 10;",
                "const LIMIT = 20;",
            ),
        ] {
            let content = format!("// about {name}\nother();\n\n{edited}\n");
            assert_eq!(
                resolved_line((name, kind, Some(signature), 1), &content),
                Some(4),
                "{signature}",
            );
        }
    }

    #[test]
    fn resolve_does_not_pick_between_method_like_calls() {
        let content = "load(1, () => {\n});\nload(2, () => {\n});\n";
        let anchor = ("load", SymbolKind::Method, Some("load(id) {"), 1);

        assert_eq!(resolved_line(anchor, content), None);
    }

    #[test]
    fn resolve_prefers_the_declaration_over_a_doc_comment_signature() {
        let content = "/// Shared docs.\nfn other() {}\n\n/// Shared docs.\nfn target() {}\n";
        let anchor = ("target", SymbolKind::Function, Some("/// Shared docs."), 1);

        assert_eq!(resolved_line(anchor, content), Some(5));
    }
}
