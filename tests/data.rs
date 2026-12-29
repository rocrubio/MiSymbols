use misymbols::data::{image, Item, EMOJIS, SYMBOLS, TONES};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

#[test]
fn every_emoji_has_an_image_and_names() {
    assert!(EMOJIS.len() > 1900, "{} emoji", EMOJIS.len());
    for emoji in EMOJIS {
        assert!(image(emoji.image).starts_with(PNG), "{}", emoji.text);
        assert!(emoji.names.iter().all(|n| !n.is_empty()), "{}", emoji.text);
    }
    for tone in TONES.iter().flatten() {
        assert!(image(tone.image).starts_with(PNG), "{}", tone.text);
    }
}

#[test]
fn every_fully_qualified_emoji_is_offered() {
    let offered: std::collections::HashSet<&str> = EMOJIS
        .iter()
        .map(|e| e.text)
        .chain(TONES.iter().flatten().map(|t| t.text))
        .collect();
    let test = std::fs::read_to_string("assets/unicode/emoji-test.txt").unwrap();
    for line in test.lines().filter(|l| l.contains("; fully-qualified")) {
        let seq: String = line
            .split(';')
            .next()
            .unwrap()
            .split_whitespace()
            .map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap())
            .collect();
        let tones: std::collections::HashSet<char> = seq
            .chars()
            .filter(|c| ('\u{1f3fb}'..='\u{1f3ff}').contains(c))
            .collect();
        if tones.len() < 2 {
            assert!(offered.contains(seq.as_str()), "missing {line}");
        }
    }
}

#[test]
fn every_symbol_has_three_names() {
    assert!(
        (1500..=2500).contains(&SYMBOLS.len()),
        "{} symbols",
        SYMBOLS.len()
    );
    for symbol in SYMBOLS {
        assert!(
            symbol.names.iter().all(|n| !n.is_empty()),
            "{}",
            symbol.text
        );
    }
}

#[test]
fn symbols_with_an_emoji_form_are_inserted_as_text() {
    let text = |c: char| SYMBOLS.iter().find(|s| s.char() == c).unwrap().text;
    assert_eq!(text('\u{2665}'), "\u{2665}\u{fe0e}");
    assert_eq!(text('\u{3a9}'), "\u{3a9}");
}

#[test]
fn exact_inserted_text() {
    let emoji = |name: &str| {
        let i = EMOJIS.iter().position(|e| e.names[0] == name).unwrap();
        Item::Emoji(i as u16)
    };
    assert_eq!(emoji("grinning face").text(0), "\u{1f600}");
    assert_eq!(emoji("thumbs up").text(3), "\u{1f44d}\u{1f3fd}");
    assert_eq!(
        emoji("family: man, woman, girl").text(0),
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"
    );
    assert_eq!(emoji("flag: Spain").text(0), "\u{1f1ea}\u{1f1f8}");
}
