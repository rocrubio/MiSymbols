use misymbols::data::SYMBOLS;
use misymbols::fonts::Fonts;

#[test]
fn every_symbol_has_a_real_glyph() {
    let fonts = Fonts::new().unwrap();
    let mut missing = Vec::new();
    for symbol in SYMBOLS {
        let c = symbol.char();
        match fonts.glyph(c, symbol.category) {
            None => missing.push(format!("{c} U+{:04X} no glyph", c as u32)),
            Some(glyph) => {
                let (_, _, ink) = fonts.raster(glyph, 32.0).unwrap();
                if !ink.contains(&true) {
                    missing.push(format!("{c} U+{:04X} blank", c as u32));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{}: {missing:#?}", missing.len());
}
