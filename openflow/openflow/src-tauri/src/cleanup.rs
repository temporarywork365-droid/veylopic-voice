//! On-device cleanup: fillers, spoken corrections, formatting, dictionary replacements.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupOptions {
    pub remove_fillers: bool,
    pub spoken_corrections: bool,
    pub format_rules: bool,
    pub replacements: Vec<Replacement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

impl Default for CleanupOptions {
    fn default() -> Self {
        Self {
            remove_fillers: true,
            spoken_corrections: true,
            format_rules: true,
            replacements: Vec::new(),
        }
    }
}

fn filler_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?ix)
            (?:^|[\s,;:])
            (?:
                u+m+|u+h+|e+r+m*|a+h+|h+m+|m+h+m+|
                you\ know|
                matlab|मतलब|
                haan+|हाँ+|हां+|
                uh+|um+
            )
            (?:$|[\s,.;:!?।])
            ",
        )
        .expect("filler regex")
    })
}

fn correction_markers() -> &'static [&'static str] {
    &[
        "no wait",
        "no, wait",
        "wait no",
        "scratch that",
        "delete that",
        "strike that",
        "i mean",
        "make that",
        "नहीं रुको",
        "नहीं नहीं",
        "मेरा मतलब",
        "nahi ruko",
        "nahin ruko",
    ]
}

/// Apply the enabled cleanup steps in a stable order.
pub fn clean(text: &str, opts: &CleanupOptions) -> String {
    let mut out = text.trim().to_string();
    if out.is_empty() {
        return out;
    }
    if opts.spoken_corrections {
        out = apply_corrections(&out);
    }
    if opts.remove_fillers {
        out = remove_fillers(&out);
    }
    if opts.format_rules {
        out = apply_formatting(&out);
    }
    out = apply_replacements(&out, &opts.replacements);
    collapse_ws(&out)
}

pub fn remove_fillers(text: &str) -> String {
    let mut current = text.to_string();
    // Repeat so adjacent fillers are all removed.
    for _ in 0..8 {
        let next = filler_re()
            .replace_all(&current, |caps: &regex::Captures| {
                let m = caps.get(0).unwrap().as_str();
                let lead = m
                    .chars()
                    .next()
                    .filter(|c| c.is_whitespace() || ",;:".contains(*c));
                let trail = m
                    .chars()
                    .last()
                    .filter(|c| c.is_whitespace() || ",.;:!?।".contains(*c));
                match (lead, trail) {
                    (Some(l), Some(t)) if l != t || m.chars().count() > 2 => {
                        // Keep surrounding punctuation/space once.
                        let mut s = String::new();
                        if !l.is_alphanumeric() {
                            s.push(l);
                        }
                        if t != l || m.starts_with(l) {
                            if t.is_whitespace() {
                                s.push(' ');
                            } else if !s.ends_with(t) {
                                s.push(t);
                            }
                        }
                        s
                    }
                    _ => " ".into(),
                }
            })
            .into_owned();
        if next == current {
            break;
        }
        current = next;
    }
    collapse_ws(&current)
}

pub fn apply_corrections(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut best: Option<(usize, usize)> = None; // start, marker_len in original? use lower indices carefully
    for marker in correction_markers() {
        if let Some(idx) = lower.rfind(marker) {
            let take = match best {
                Some((prev, _)) if prev > idx => false,
                Some((prev, prev_len)) if prev == idx && prev_len >= marker.len() => false,
                _ => true,
            };
            if take {
                best = Some((idx, marker.len()));
            }
        }
    }
    let Some((idx, _marker_len)) = best else {
        return text.to_string();
    };

    // Map byte index from lowercase back to original. For ASCII this is identical;
    // for Unicode, lowercase can change length. Search the original case-insensitively.
    let marker = &correction_markers()
        .iter()
        .find(|m| lower[idx..].starts_with(*m) || text.to_lowercase()[idx..].starts_with(*m))
        .copied()
        .unwrap_or("no wait");
    let orig_idx = find_ci(text, marker).unwrap_or(idx);
    let before = text[..orig_idx].trim_end();
    let after =
        text[orig_idx + marker.len()..].trim_start_matches(|c: char| c == ',' || c.is_whitespace());

    if marker.contains("scratch") || marker.contains("delete") || marker.contains("strike") {
        return after.trim().to_string();
    }

    // Drop the last phrase of `before` (up to 6 words) and keep the correction.
    let kept = drop_last_phrase(before);
    let mut out = String::new();
    if !kept.is_empty() {
        out.push_str(kept.trim_end_matches(|c: char| c == ',' || c == ';'));
        if !after.is_empty() {
            out.push(' ');
        }
    }
    out.push_str(after);
    out.trim().to_string()
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let h = hay.to_lowercase();
    let n = needle.to_lowercase();
    h.rfind(&n).and_then(|i| {
        // If lowercasing preserved length, the index is valid.
        if h.len() == hay.len() {
            Some(i)
        } else {
            hay.to_lowercase()
                .char_indices()
                .nth(h[..i].chars().count())
                .map(|(b, _)| b)
                .or(Some(i.min(hay.len())))
        }
    })
}

fn drop_last_phrase(before: &str) -> &str {
    let trimmed = before.trim_end();
    if trimmed.is_empty() {
        return trimmed;
    }
    // Prefer cutting at the last comma/clause break.
    if let Some(i) = trimmed.rfind([',', ';', '—', '–']) {
        return trimmed[..i].trim_end();
    }
    // Otherwise drop the last 1–4 words, keeping at least something if the utterance is long.
    let words: Vec<(usize, &str)> = trimmed.split_word_indices().collect();
    if words.len() <= 1 {
        return "";
    }
    let drop = if words.len() > 6 {
        3
    } else {
        1.max(
            words
                .len()
                .saturating_sub(words.len().saturating_sub(2).max(1)),
        )
    };
    let drop = drop.min(words.len() - 1).max(1);
    let cut = words[words.len() - drop].0;
    trimmed[..cut].trim_end()
}

trait SplitWordIndices<'a> {
    fn split_word_indices(&'a self) -> WordIndices<'a>;
}
impl<'a> SplitWordIndices<'a> for str {
    fn split_word_indices(&'a self) -> WordIndices<'a> {
        WordIndices { s: self, pos: 0 }
    }
}
struct WordIndices<'a> {
    s: &'a str,
    pos: usize,
}
impl<'a> Iterator for WordIndices<'a> {
    type Item = (usize, &'a str);
    fn next(&mut self) -> Option<Self::Item> {
        let bytes = self.s.as_bytes();
        while self.pos < self.s.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        // skip unicode whitespace
        while self.pos < self.s.len() {
            let ch = self.s[self.pos..].chars().next().unwrap();
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        if self.pos >= self.s.len() {
            return None;
        }
        let start = self.pos;
        while self.pos < self.s.len() {
            let ch = self.s[self.pos..].chars().next().unwrap();
            if ch.is_whitespace() {
                break;
            }
            self.pos += ch.len_utf8();
        }
        Some((start, &self.s[start..self.pos]))
    }
}

pub fn apply_formatting(text: &str) -> String {
    let mut s = text.to_string();
    let spoken = [
        (" new paragraph ", "\n\n"),
        (" new line ", "\n"),
        (" next line ", "\n"),
        (" question mark", "?"),
        (" exclamation mark", "!"),
        (" exclamation point", "!"),
        (" full stop", "."),
        (" period", "."),
        (" comma", ","),
        (" colon", ":"),
        (" semicolon", ";"),
        (" open quote", " \""),
        (" close quote", "\" "),
        (" dash", " — "),
    ];
    let lower = s.to_lowercase();
    // Replace spoken punctuation from the end so indices stay valid by rebuilding.
    let mut rebuilt = s.clone();
    for (spoken_form, repl) in spoken {
        rebuilt = replace_ci(&rebuilt, spoken_form.trim(), repl);
    }
    s = rebuilt;
    let _ = lower;

    s = s
        .replace(" ,", ",")
        .replace(" .", ".")
        .replace(" ?", "?")
        .replace(" !", "!");
    s = collapse_ws_keep_newlines(&s);
    s = capitalize_sentences(&s);
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let last = trimmed.chars().last().unwrap();
    if !matches!(last, '.' | '?' | '!' | '।' | ':' | '"' | '\'' | ')') {
        // Hindi sentences often end with danda already; otherwise add a period for Latin text.
        if trimmed.chars().any(|c| c.is_ascii_alphabetic()) {
            return format!("{trimmed}.");
        }
    }
    trimmed.to_string()
}

fn replace_ci(hay: &str, needle: &str, repl: &str) -> String {
    let lower_hay = hay.to_lowercase();
    let lower_needle = needle.to_lowercase();
    if lower_hay.len() != hay.len() {
        // Unicode case fold changed length; fall back to simple replace of exact and lowercase.
        return hay.replace(needle, repl).replace(&lower_needle, repl);
    }
    let mut out = String::new();
    let mut i = 0;
    while let Some(rel) = lower_hay[i..].find(&lower_needle) {
        let at = i + rel;
        // word boundary-ish
        let before_ok = at == 0 || !hay[..at].chars().last().unwrap().is_alphanumeric();
        let end = at + needle.len();
        let after_ok = end >= hay.len() || !hay[end..].chars().next().unwrap().is_alphanumeric();
        if before_ok && after_ok {
            out.push_str(&hay[i..at]);
            out.push_str(repl);
            i = end;
        } else {
            out.push_str(&hay[i..at + 1]);
            i = at + 1;
        }
    }
    out.push_str(&hay[i..]);
    out
}

fn capitalize_sentences(text: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in text.chars() {
        if cap_next && ch.is_alphabetic() {
            for c in ch.to_uppercase() {
                out.push(c);
            }
            cap_next = false;
        } else {
            out.push(ch);
            if matches!(ch, '.' | '?' | '!' | '।' | '\n') {
                cap_next = true;
            } else if !ch.is_whitespace() && ch != '"' && ch != '\'' {
                cap_next = false;
            }
        }
    }
    out
}

pub fn apply_replacements(text: &str, reps: &[Replacement]) -> String {
    let mut out = text.to_string();
    for r in reps {
        if r.from.trim().is_empty() {
            continue;
        }
        out = replace_word_ci(&out, r.from.trim(), &r.to);
    }
    out
}

fn replace_word_ci(hay: &str, needle: &str, repl: &str) -> String {
    replace_ci(hay, needle, repl)
}

fn collapse_ws(text: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() && ch != '\n' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
            }
            prev_space = true;
        } else {
            if ch == '\n' {
                while out.ends_with(' ') {
                    out.pop();
                }
            }
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn collapse_ws_keep_newlines(text: &str) -> String {
    text.lines()
        .map(collapse_ws)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> CleanupOptions {
        CleanupOptions::default()
    }

    #[test]
    fn removes_english_fillers() {
        let got = clean("um so uh we should ship this", &opts());
        assert!(!got.to_lowercase().contains(" um"));
        assert!(!got.to_lowercase().starts_with("um"));
        assert!(got.to_lowercase().contains("ship this"));
        assert!(!got.to_lowercase().contains(" uh"));
    }

    #[test]
    fn removes_hindi_fillers() {
        let got = remove_fillers("matlab aaj meeting hai haan");
        let low = got.to_lowercase();
        assert!(!low.contains("matlab"), "{got}");
        assert!(!low.contains("haan"), "{got}");
        assert!(low.contains("meeting"), "{got}");
    }

    #[test]
    fn correction_no_wait_replaces_tail() {
        let got = apply_corrections("Send the report on Monday no wait Tuesday");
        let low = got.to_lowercase();
        assert!(low.contains("tuesday"), "{got}");
        assert!(!low.contains("monday"), "{got}");
        assert!(!low.contains("no wait"), "{got}");
    }

    #[test]
    fn correction_scratch_that_drops_prefix() {
        let got = apply_corrections("Call Alex tomorrow. Scratch that, email Priya tonight");
        let low = got.to_lowercase();
        assert!(low.contains("email priya"), "{got}");
        assert!(!low.contains("call alex"), "{got}");
    }

    #[test]
    fn correction_make_that() {
        let got = apply_corrections("Book the room for Thursday make that Friday");
        let low = got.to_lowercase();
        assert!(low.contains("friday"), "{got}");
        assert!(!low.contains("thursday"), "{got}");
    }

    #[test]
    fn hindi_correction_marker() {
        let got = apply_corrections("कल मिलते हैं नहीं रुको परसों मिलते हैं");
        assert!(got.contains("परसों"), "{got}");
        assert!(!got.contains("नहीं रुको"), "{got}");
    }

    #[test]
    fn spoken_punctuation_and_caps() {
        let got = apply_formatting("hello comma how are you question mark");
        assert!(got.starts_with("Hello"), "{got}");
        assert!(got.contains(','), "{got}");
        assert!(got.ends_with('?'), "{got}");
    }

    #[test]
    fn adds_period_to_latin_sentence() {
        let got = apply_formatting("please send the notes");
        assert_eq!(got, "Please send the notes.");
    }

    #[test]
    fn dictionary_replacement() {
        let reps = vec![Replacement {
            from: "open flow".into(),
            to: "OpenFlow".into(),
        }];
        let got = apply_replacements("I use open flow every day", &reps);
        assert!(got.contains("OpenFlow"), "{got}");
    }

    #[test]
    fn empty_stays_empty() {
        assert_eq!(clean("   ", &opts()), "");
    }

    #[test]
    fn new_line_command() {
        let got = apply_formatting("first line new line second line");
        assert!(got.contains('\n'), "{got}");
        assert!(got.to_lowercase().contains("second"), "{got}");
    }
}
