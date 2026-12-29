//! Name search over emoji and symbols in English, Catalan and Spanish at once.
//!
//! Every entry has a pre-folded search text: names separated by `|`, a tab, then
//! keywords. Ranking: exact name, name prefix, word prefix, keyword, substring;
//! within each of these, symbols come before emoji.

use crate::data::{Item, EMOJIS, SYMBOLS};
use crate::fold::fold;

const MAX_RESULTS: usize = 300;

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| {
        c.is_whitespace() || matches!(c, '|' | '\t' | '-' | ':' | ',' | '(' | ')' | '.' | '\'')
    })
    .filter(|w| !w.is_empty())
}

fn every_word_starts_one_of(query: &[&str], text: &str) -> bool {
    query.iter().all(|q| words(text).any(|w| w.starts_with(q)))
}

/// Lower is better; the second number prefers the closest (shortest) name.
fn rank(search: &str, query: &str, parts: &[&str]) -> Option<(u8, usize)> {
    let names = search.split('\t').next().unwrap_or("");
    let mut best: Option<(u8, usize)> = None;
    for name in names.split('|') {
        let class = if name == query {
            0
        } else if let Some(rest) = name.strip_prefix(query) {
            // "cor vermell" beats "corona" for "cor".
            if rest.starts_with(|c: char| !c.is_alphanumeric()) {
                1
            } else {
                2
            }
        } else if !parts.is_empty() && every_word_starts_one_of(parts, name) {
            3
        } else {
            continue;
        };
        let candidate = (class, name.len());
        best = Some(best.map_or(candidate, |b| b.min(candidate)));
    }
    if best.is_some() {
        return best;
    }
    if !parts.is_empty() && every_word_starts_one_of(parts, search) {
        Some((4, names.len()))
    } else if !parts.is_empty() && parts.iter().all(|p| search.contains(p)) {
        Some((5, names.len()))
    } else {
        None
    }
}

fn bare(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().filter(|&c| c != '\u{fe0f}' && c != '\u{fe0e}')
}

/// Returns the matching items, best first.
pub fn search(query: &str) -> Vec<Item> {
    let typed = query.trim();
    if typed.is_empty() {
        return Vec::new();
    }
    let folded = fold(typed);
    let parts: Vec<&str> = words(&folded).collect();
    let joined = folded.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut found: Vec<(u8, bool, usize, usize, Item)> = Vec::new();
    let symbols = SYMBOLS
        .iter()
        .enumerate()
        .map(|(i, s)| (Item::Symbol(i as u16), s.text, s.search));
    let emojis = EMOJIS
        .iter()
        .enumerate()
        .map(|(i, e)| (Item::Emoji(i as u16), e.text, e.search));
    for (order, (item, text, haystack)) in symbols.chain(emojis).enumerate() {
        // Typing the character itself finds it.
        let ranked = if !text.is_empty() && bare(text).eq(bare(typed)) {
            Some((0, 0))
        } else if joined.is_empty() {
            None
        } else {
            rank(haystack, &joined, &parts)
        };
        if let Some((class, length)) = ranked {
            let emoji = matches!(item, Item::Emoji(_));
            found.push((class, emoji, length, order, item));
        }
    }
    found.sort_unstable_by_key(|f| (f.0, f.1, f.2, f.3));
    found.truncate(MAX_RESULTS);
    found.into_iter().map(|f| f.4).collect()
}
