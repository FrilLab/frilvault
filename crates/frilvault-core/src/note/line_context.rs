//! Fingerprints that let line notes follow the code they were written on.
//!
//! line note가 작성된 코드를 따라가도록 하는 지문입니다.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

/// Fingerprints of an anchored line and its nearest non-blank neighbours.
///
/// Only 32-bit fingerprints are stored, never source text, so a Shared Vault does
/// not gain a copy of the annotated code (for example a line in a `.env` file).
///
/// 앵커된 줄과 가장 가까운 비어 있지 않은 이웃 줄의 지문입니다. 소스 원문은
/// 저장하지 않습니다.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct LineContext {
    pub line: u32,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<u32>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u32>,
}

impl LineContext {
    /// Builds a context from line text, for callers whose buffer is not on disk yet.
    pub fn from_text(line: &str, before: Option<&str>, after: Option<&str>) -> Self {
        Self {
            line: fingerprint(line),
            before: before.map(fingerprint),
            after: after.map(fingerprint),
        }
    }

    fn matching_neighbours(&self, line: &SourceLine) -> u8 {
        u8::from(line.context.before == self.before) + u8::from(line.context.after == self.after)
    }
}

struct SourceLine {
    context: LineContext,
    /// Lines such as `}` or blank lines repeat too often to identify a location alone.
    distinctive: bool,
}

/// Source text prepared for locating several line anchors.
pub(crate) struct SourceLines {
    lines: Vec<SourceLine>,
}

impl SourceLines {
    pub(crate) fn new(content: &str) -> Self {
        let mut lines: Vec<SourceLine> = Vec::new();
        let mut before = None;

        for text in content.lines() {
            let line = fingerprint(text);
            lines.push(SourceLine {
                context: LineContext {
                    line,
                    before,
                    after: None,
                },
                distinctive: text.chars().any(char::is_alphanumeric),
            });
            if !text.trim().is_empty() {
                before = Some(line);
            }
        }

        let blank = fingerprint("");
        let mut after = None;
        for line in lines.iter_mut().rev() {
            line.context.after = after;
            if line.context.line != blank {
                after = Some(line.context.line);
            }
        }

        Self { lines }
    }

    /// Captures the context of a 1-based line, or `None` when it is out of range.
    pub(crate) fn capture(&self, line: u32) -> Option<LineContext> {
        let index = usize::try_from(line).ok()?.checked_sub(1)?;
        self.lines.get(index).map(|line| line.context)
    }

    /// Returns the current 1-based line for an anchor, or `None` when nothing matches.
    ///
    /// Preference order: the same text next to a known neighbour, the slot between
    /// both known neighbours (the line itself was edited), then the same text when it
    /// occurs exactly once. Ties go to the match closest to the stored line.
    pub(crate) fn locate(&self, stored_line: u32, context: &LineContext) -> Option<u32> {
        let same_text = || {
            self.numbered()
                .filter(|(_, line)| line.context.line == context.line)
        };

        let beside_neighbour = same_text()
            .map(|(number, line)| (context.matching_neighbours(line), number))
            .filter(|(neighbours, _)| *neighbours > 0)
            .max_by_key(|(neighbours, number)| (*neighbours, Reverse(number.abs_diff(stored_line))))
            .map(|(_, number)| number);
        if beside_neighbour.is_some() {
            return beside_neighbour;
        }

        if context.before.is_some() && context.after.is_some() {
            let edited_in_place = self
                .numbered()
                .filter(|(_, line)| context.matching_neighbours(line) == 2)
                .map(|(number, _)| number)
                .min_by_key(|number| number.abs_diff(stored_line));
            if edited_in_place.is_some() {
                return edited_in_place;
            }
        }

        let mut distinctive = same_text().filter(|(_, line)| line.distinctive);
        match (distinctive.next(), distinctive.next()) {
            (Some((number, _)), None) => Some(number),
            _ => None,
        }
    }

    /// Whether the source holds the anchored line together with both neighbours.
    pub(crate) fn contains(&self, context: &LineContext) -> bool {
        self.lines
            .iter()
            .any(|line| line.distinctive && line.context == *context)
    }

    fn numbered(&self) -> impl Iterator<Item = (u32, &SourceLine)> {
        (1u32..).zip(&self.lines)
    }
}

/// 32-bit FNV-1a over the trimmed line, so re-indenting does not lose the anchor.
///
/// The value is persisted; changing this function orphans existing contexts.
fn fingerprint(text: &str) -> u32 {
    text.trim().bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locate(before_edit: &str, line: u32, after_edit: &str) -> Option<u32> {
        let context = SourceLines::new(before_edit).capture(line).unwrap();
        SourceLines::new(after_edit).locate(line, &context)
    }

    #[test]
    fn follows_a_line_when_code_is_inserted_or_removed_above() {
        assert_eq!(locate("a\nb\nc\nd\n", 3, "x\ny\na\nb\nc\nd\n"), Some(5));
        assert_eq!(locate("a\nb\nc\nd\n", 3, "b\nc\nd\n"), Some(2));
    }

    #[test]
    fn ignores_indentation_and_line_ending_changes() {
        assert_eq!(
            locate("a\nb\nc\n", 2, "{\r\n  a\r\n  b\r\n  c\r\n"),
            Some(3)
        );
    }

    #[test]
    fn follows_a_line_that_was_edited_in_place() {
        assert_eq!(locate("a\nb\nc\n", 2, "x\na\nb2\nc\n"), Some(3));
    }

    #[test]
    fn repeated_lines_are_told_apart_by_their_neighbours() {
        let before = "one\nreturn 0\ntwo\nthree\nreturn 0\nfour\n";
        let after = "x\ny\nz\none\nreturn 0\ntwo\nthree\nreturn 0\nfour\n";
        assert_eq!(locate(before, 2, after), Some(5));
        assert_eq!(locate(before, 5, after), Some(8));
    }

    #[test]
    fn follows_a_unique_line_moved_to_a_new_place() {
        assert_eq!(locate("a\nb\nc\n", 2, "a\nc\nx\ny\nb\nz\n"), Some(5));
    }

    #[test]
    fn does_not_guess_between_unrelated_matches() {
        assert_eq!(locate("a\n}\nb\n", 2, "x\n}\ny\n"), None);
        assert_eq!(locate("a\nq\nb\n", 2, "x\nq\ny\nq\nz\n"), None);
    }

    #[test]
    fn fingerprint_is_stable_across_releases() {
        assert_eq!(fingerprint(""), 0x811c_9dc5);
        assert_eq!(fingerprint("  foobar "), 0xbf9c_f968);
    }
}
