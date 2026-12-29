use misymbols::data::Item;
use misymbols::search::search;

/// The first `n` results, as inserted text.
fn top(query: &str, n: usize) -> Vec<String> {
    search(query)
        .into_iter()
        .take(n)
        .map(|item| item.text(0).trim_end_matches('\u{fe0e}').to_string())
        .collect()
}

fn assert_in_top(query: &str, wanted: &str, n: usize) {
    let found = top(query, n);
    assert!(
        found.iter().any(|t| t == wanted),
        "{query}: {wanted} not in {found:?}"
    );
}

#[test]
fn greek_and_units() {
    assert_in_top("pi", "π", 3);
    assert_eq!(top("ohm", 1), ["Ω"]);
    assert_eq!(top("ohmio", 1), ["Ω"]);
    assert_in_top("micro", "µ", 3);
    assert_in_top("delta", "δ", 5);
    assert_in_top("grau", "°", 5);
    assert_in_top("grado", "°", 5);
    assert_in_top("degree", "°", 5);
    assert_in_top("euro", "€", 5);
    assert_in_top("approx", "≈", 5);
    for q in ["infinity", "infinit", "infinito"] {
        assert_in_top(q, "∞", 3);
    }
    for q in ["sum", "sumatori", "sumatorio"] {
        assert_in_top(q, "∑", 5);
    }
}

#[test]
fn hearts_in_three_languages() {
    for q in ["cor", "corazón", "corazon", "CORAZÓN", "heart"] {
        let found = top(q, 40);
        assert!(
            found.iter().any(|t| t == "❤\u{fe0f}" || t == "♥"),
            "{q}: {found:?}"
        );
    }
}

#[test]
fn arrows_and_mixed_results() {
    let found = search("fletxa");
    for wanted in ["→", "←"] {
        assert!(found.iter().any(|i| i.text(0) == wanted), "{wanted}");
    }
    let found = search("flecha");
    assert!(found.iter().any(|i| matches!(i, Item::Symbol(_))));
    let found = search("heart");
    assert!(found.iter().any(|i| matches!(i, Item::Symbol(_))));
    assert!(found.iter().any(|i| matches!(i, Item::Emoji(_))));
}

#[test]
fn multiple_words_any_order_and_the_character_itself() {
    assert_eq!(top("face grinning", 1), ["\u{1f600}"]);
    assert_eq!(top("Ω", 1), ["Ω"]);
    assert_eq!(top("≠", 1), ["≠"]);
    assert_eq!(top("\u{1f600}", 1), ["\u{1f600}"]);
    assert!(search("zzzzqqq").is_empty());
    assert!(search("   ").is_empty());
}

#[test]
fn a_keystroke_takes_under_10_ms() {
    let queries = ["a", "p", "pi", "cor", "flecha", "face with", "zzzz"];
    let start = std::time::Instant::now();
    for q in queries {
        search(q);
    }
    let per_query = start.elapsed() / queries.len() as u32;
    println!("search: {per_query:?} per query");
    if !cfg!(debug_assertions) {
        assert!(per_query.as_millis() < 10, "{per_query:?}");
    }
}

#[test]
fn the_obvious_answer_comes_first() {
    for q in ["cor", "heart", "corazón", "corazon", "Heart"] {
        assert_in_top(q, "\u{2764}\u{fe0f}", 5);
    }
    assert_eq!(top("pi", 1), ["π"]);
    assert_eq!(top("ohm", 1), ["Ω"]);
}

#[test]
fn symbols_come_first() {
    for q in ["heart", "arrow", "star"] {
        assert!(matches!(search(q)[0], Item::Symbol(_)), "{q}");
    }
}

/// The dot of the Catalan "l·l" need not be typed.
#[test]
fn catalan_middle_dot_is_optional() {
    for q in ["no paral·lel a", "no parallel a"] {
        assert_eq!(top(q, 1), ["∦"], "{q}");
    }
    for q in ["col·lecció", "colleccio"] {
        assert_in_top(q, "∪", 10);
    }
}
