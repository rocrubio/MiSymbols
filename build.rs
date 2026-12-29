//! Turns the data in `assets/` into static tables, packs the emoji images into
//! one blob and writes the Windows resources (icon and manifest).

use std::collections::{HashMap, HashSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use windows::core::PCSTR;
use windows::Win32::Graphics::Direct3D::Fxc::{
    D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS,
};
use windows::Win32::Graphics::Direct3D::ID3DBlob;

#[path = "src/fold.rs"]
mod fold;
use fold::fold;

const LANGS: [&str; 3] = ["en", "ca", "es"];
const SYMBOL_CATEGORIES: [&str; 13] = [
    "Punctuation",
    "Currency",
    "Math",
    "Arrows",
    "Greek",
    "Latin",
    "Numbers",
    "Letters",
    "Shapes",
    "Symbols",
    "Technical",
    "Music",
    "Box",
];
/// The section titles shown, in the same order as the keys above.
const SYMBOL_TITLES: [&str; 13] = [
    "Punctuation",
    "Currency",
    "Math",
    "Arrows",
    "Greek",
    "Latin letters",
    "Numbers & fractions",
    "Letterlike & units",
    "Shapes",
    "Stars & symbols",
    "Technical",
    "Music & games",
    "Box drawing",
];
/// What people call an emoji whose official name is longer: matched like its
/// name, so that it comes before the many others containing the word.
const EMOJI_ALIASES: [(&str, &[&str]); 1] = [("\u{2764}\u{fe0f}", &["heart", "cor", "corazón"])];

#[derive(Default, Clone)]
struct Annotation {
    name: String,
    keywords: Vec<String>,
}

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=src/fold.rs");
    println!("cargo:rerun-if-changed=src/glass.hlsl");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let assets = PathBuf::from("assets");
    let mut code = String::new();
    let mut blob = Vec::new();
    let emoji_bases = write_emoji(&assets, &mut code, &mut blob);
    write_symbols(&assets, &emoji_bases, &mut code);
    fs::write(out.join("data.rs"), code).unwrap();
    fs::write(out.join("images.bin"), blob).unwrap();
    write_resources(&assets, &out);
    compile_shaders(&out);
}

fn compile_shaders(out: &Path) {
    let source = fs::read("src/glass.hlsl").unwrap();
    for (entry, profile) in [
        ("fullscreen_vs", "vs_4_0"),
        ("scene_ps", "ps_4_0"),
        ("final_ps", "ps_4_0"),
    ] {
        let name = format!("{entry}\0");
        let target = format!("{profile}\0");
        let (mut code, mut errors) = (None, None);
        let done = unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                PCSTR::null(),
                None,
                None,
                PCSTR(name.as_ptr()),
                PCSTR(target.as_ptr()),
                D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        let bytes = |blob: &ID3DBlob| unsafe {
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
        };
        if let Err(error) = done {
            let log = errors.as_ref().map(|e| String::from_utf8_lossy(bytes(e)));
            panic!("{entry}: {error}\n{}", log.unwrap_or_default());
        }
        fs::write(out.join(format!("{entry}.cso")), bytes(&code.unwrap())).unwrap();
    }
}

fn strip_fe0f(s: &str) -> String {
    s.chars().filter(|&c| c != '\u{fe0f}').collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn load_annotations(assets: &Path, lang: &str) -> HashMap<String, Annotation> {
    let mut map: HashMap<String, Annotation> = HashMap::new();
    for dir in ["annotations", "annotationsDerived"] {
        let path = assets.join(format!("unicode/cldr/{dir}/{lang}.xml"));
        for line in fs::read_to_string(path).unwrap().lines() {
            let Some(rest) = line.trim().strip_prefix("<annotation cp=\"") else {
                continue;
            };
            let (cp, rest) = rest.split_once('"').unwrap();
            let (attrs, rest) = rest.split_once('>').unwrap();
            let text = unescape(rest.split_once("</annotation>").unwrap().0);
            let entry = map.entry(strip_fe0f(&unescape(cp))).or_default();
            if attrs.contains("tts") {
                entry.name = text;
            } else {
                entry.keywords = text.split('|').map(|k| k.trim().to_string()).collect();
            }
        }
    }
    map
}

/// Folded search text: names separated by `|`, a tab, then keywords.
fn search_text<'a>(
    names: impl IntoIterator<Item = &'a str>,
    keywords: impl IntoIterator<Item = &'a str>,
) -> String {
    let mut seen = HashSet::new();
    let mut join = |it: Vec<&str>| -> String {
        it.into_iter()
            .map(fold)
            .filter(|s| !s.is_empty() && seen.insert(s.clone()))
            .collect::<Vec<_>>()
            .join("|")
    };
    let names = join(names.into_iter().collect());
    let keywords = join(keywords.into_iter().collect());
    format!("{names}\t{keywords}")
}

struct RawEmoji {
    seq: String,
    group: usize,
    english: String,
}

fn is_tone(c: char) -> bool {
    ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)
}

fn image_for(assets: &Path, seq: &str) -> Vec<u8> {
    let hex = |keep_fe0f: bool| {
        seq.chars()
            .filter(|&c| keep_fe0f || c != '\u{fe0f}')
            .map(|c| format!("{:x}", c as u32))
            .collect::<Vec<_>>()
            .join("-")
    };
    // Twemoji file names drop FE0F except inside ZWJ sequences.
    let zwj = seq.contains('\u{200d}');
    for name in [hex(zwj), hex(!zwj)] {
        if let Ok(bytes) = fs::read(assets.join(format!("twemoji/{name}.png"))) {
            return bytes;
        }
    }
    panic!("no Twemoji image for {}", hex(true));
}

fn push_blob(blob: &mut Vec<u8>, bytes: &[u8]) -> String {
    let start = blob.len();
    blob.extend_from_slice(bytes);
    format!("({start}, {})", bytes.len())
}

/// Writes the emoji tables and returns every code point that has an emoji form.
fn write_emoji(assets: &Path, code: &mut String, blob: &mut Vec<u8>) -> HashSet<char> {
    let text = fs::read_to_string(assets.join("unicode/emoji-test.txt")).unwrap();
    let annotations: Vec<_> = LANGS.iter().map(|l| load_annotations(assets, l)).collect();

    let mut groups: Vec<String> = Vec::new();
    let mut emojis: Vec<RawEmoji> = Vec::new();
    let mut toned: HashMap<String, [Option<String>; 5]> = HashMap::new();
    let mut bases = HashSet::new();
    for line in text.lines() {
        if let Some(group) = line.strip_prefix("# group: ") {
            if group != "Component" {
                groups.push(group.to_string());
            }
            continue;
        }
        let Some((cps, rest)) = line.split_once(';') else {
            continue;
        };
        if line.starts_with('#') {
            continue;
        }
        let seq: String = cps
            .split_whitespace()
            .map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap())
            .collect();
        let status = rest.split('#').next().unwrap().trim();
        if seq.chars().count() <= 2 && seq.chars().nth(1).is_none_or(|c| c == '\u{fe0f}') {
            bases.insert(seq.chars().next().unwrap());
        }
        if status != "fully-qualified" {
            continue;
        }
        let tones: HashSet<char> = seq.chars().filter(|&c| is_tone(c)).collect();
        if tones.len() > 1 {
            continue; // Mixed two-person tones are out of scope.
        }
        if let Some(&tone) = tones.iter().next() {
            let base: String = seq
                .chars()
                .filter(|&c| !is_tone(c) && c != '\u{fe0f}')
                .collect();
            let index = tone as usize - 0x1f3fb;
            toned.entry(base).or_default()[index] = Some(seq);
            continue;
        }
        // "# 😀 E1.0 grinning face"
        let comment = rest.split_once('#').unwrap().1.trim();
        let english = comment.splitn(3, ' ').nth(2).unwrap().to_string();
        emojis.push(RawEmoji {
            seq,
            group: groups.len() - 1,
            english,
        });
    }

    writeln!(
        code,
        "pub static EMOJI_GROUPS: [&str; {}] = {groups:?};",
        groups.len()
    )
    .unwrap();
    let mut table = String::new();
    let mut tone_table = String::new();
    let mut tone_count = 0usize;
    let mut missing_translations = 0usize;
    for emoji in &emojis {
        let key = strip_fe0f(&emoji.seq);
        let found: Vec<_> = annotations
            .iter()
            .map(|a| a.get(&key).cloned().unwrap_or_default())
            .collect();
        let mut names: Vec<String> = Vec::new();
        for (i, a) in found.iter().enumerate() {
            if a.name.is_empty() {
                missing_translations += 1;
            }
            names.push(match () {
                _ if !a.name.is_empty() => a.name.clone(),
                _ if i == 0 => emoji.english.clone(),
                _ => names[0].clone(),
            });
        }
        let keywords = found
            .iter()
            .flat_map(|a| a.keywords.iter().map(String::as_str));
        let aliases = EMOJI_ALIASES
            .iter()
            .filter(|(seq, _)| *seq == emoji.seq)
            .flat_map(|(_, aliases)| aliases.iter().copied());
        let search = search_text(
            names
                .iter()
                .map(String::as_str)
                .chain([emoji.english.as_str()])
                .chain(aliases),
            keywords,
        );
        let image = push_blob(blob, &image_for(assets, &emoji.seq));
        let tones = match toned.remove(&key) {
            Some(variants) => {
                let mut entry = String::from("[");
                for seq in variants {
                    let seq = seq.expect("all five skin tones");
                    let image = push_blob(blob, &image_for(assets, &seq));
                    write!(entry, "Tone {{ text: {seq:?}, image: {image} }},").unwrap();
                }
                writeln!(tone_table, "{entry}],").unwrap();
                tone_count += 1;
                format!("Some({})", tone_count - 1)
            }
            None => "None".to_string(),
        };
        writeln!(
            table,
            "Emoji {{ text: {:?}, group: {}, names: {names:?}, search: {search:?}, image: {image}, tones: {tones} }},",
            emoji.seq, emoji.group
        )
        .unwrap();
    }
    assert!(
        toned.is_empty(),
        "skin tone variants without a base: {:?}",
        toned.keys()
    );
    assert_eq!(missing_translations, 0, "emoji without a CLDR name");

    writeln!(code, "pub static EMOJIS: &[Emoji] = &[\n{table}];").unwrap();
    writeln!(code, "pub static TONES: &[[Tone; 5]] = &[\n{tone_table}];").unwrap();
    bases
}

fn write_symbols(assets: &Path, emoji_bases: &HashSet<char>, code: &mut String) {
    let text = fs::read_to_string(assets.join("symbols.tsv")).unwrap();
    let mut table = String::new();
    let mut seen = HashSet::new();
    let mut last_category = 0;
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 7, "bad symbol line: {line}");
        let category = SYMBOL_CATEGORIES
            .iter()
            .position(|&c| c == f[0])
            .expect("category");
        assert!(
            category >= last_category,
            "symbol categories out of order: {line}"
        );
        last_category = category;
        let mut chars = f[1].chars();
        let c = chars.next().unwrap();
        assert!(
            chars.next().is_none() && seen.insert(c),
            "bad or repeated symbol: {line}"
        );
        let names = [f[2], f[3], f[4]];
        assert!(names.iter().all(|n| !n.is_empty()), "missing name: {line}");
        let search = search_text(names.into_iter().chain(f[5].split(';')), f[6].split(';'));
        // A character with an emoji form is inserted with the text selector.
        let mut insert = c.to_string();
        if emoji_bases.contains(&c) {
            insert.push('\u{fe0e}');
        }
        writeln!(
            table,
            "Symbol {{ text: {insert:?}, category: {category}, names: {names:?}, search: {search:?} }},"
        )
        .unwrap();
    }
    writeln!(
        code,
        "pub static SYMBOL_CATEGORIES: [&str; {}] = {SYMBOL_TITLES:?};",
        SYMBOL_TITLES.len()
    )
    .unwrap();
    writeln!(code, "pub static SYMBOLS: &[Symbol] = &[\n{table}];").unwrap();
}

/// One entry of a compiled resource (`.res`) file.
fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for ordinal in [kind, id] {
        out.extend(0xffffu16.to_le_bytes());
        out.extend(ordinal.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes()); // data version
    out.extend(0x1030u16.to_le_bytes()); // memory flags
    out.extend(0x0409u16.to_le_bytes()); // language
    out.extend([0u8; 8]); // version, characteristics
    out.extend(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="MiSymbols" version="1.0.0.0"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

/// One node of a VERSIONINFO tree: a header, a key, a value and children, each
/// part starting on a multiple of four bytes.
fn version_node(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    fn align(v: &mut Vec<u8>) {
        while !v.len().is_multiple_of(4) {
            v.push(0);
        }
    }
    // Text lengths count UTF-16 units.
    let length = if text { value.len() / 2 } else { value.len() };
    let mut node = vec![0, 0];
    node.extend((length as u16).to_le_bytes());
    node.extend(u16::from(text).to_le_bytes());
    node.extend(key.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()));
    align(&mut node);
    node.extend(value);
    for child in children {
        align(&mut node);
        node.extend(child);
    }
    let size = node.len() as u16;
    node[..2].copy_from_slice(&size.to_le_bytes());
    node
}

/// The version and name shown in the file's properties.
fn version_info() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap());
    let mut next = || parts.next().unwrap_or(0);
    let (major, minor, patch) = (next(), next(), next());
    let high = (major << 16) | minor;
    let low = patch << 16;
    // VS_FIXEDFILEINFO.
    let fixed: Vec<u8> = [
        0xfeef_04bdu32,
        0x0001_0000,
        high,
        low,
        high,
        low,
        0x3f,
        0,
        0x0004_0004,
        1,
        0,
        0,
        0,
    ]
    .iter()
    .flat_map(|v| v.to_le_bytes())
    .collect();
    let string = |key: &str, value: &str| {
        let value: Vec<u8> = value
            .encode_utf16()
            .chain([0])
            .flat_map(|c| c.to_le_bytes())
            .collect();
        version_node(key, &value, true, &[])
    };
    let strings = [
        string("CompanyName", "rocrubio"),
        string("FileDescription", "MiSymbols"),
        string("FileVersion", version),
        string("InternalName", "misymbols"),
        string("LegalCopyright", "Copyright © 2026 rocrubio. GPL-3.0-only"),
        string("OriginalFilename", "misymbols.exe"),
        string("ProductName", "MiSymbols"),
        string("ProductVersion", version),
    ];
    // US English, Unicode.
    let table = version_node("040904b0", &[], true, &strings);
    let info = version_node("StringFileInfo", &[], true, &[table]);
    let translation = version_node("Translation", &[0x09, 0x04, 0xb0, 0x04], false, &[]);
    let variables = version_node("VarFileInfo", &[], true, &[translation]);
    version_node("VS_VERSION_INFO", &fixed, false, &[info, variables])
}

fn write_resources(assets: &Path, out: &Path) {
    let ico = fs::read(assets.join("app.ico")).unwrap();
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut res = Vec::new();
    // Every .res file starts with an empty entry.
    res.extend(0u32.to_le_bytes());
    res.extend(32u32.to_le_bytes());
    res.extend([0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0]);
    res.extend([0u8; 16]);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let entry = &ico[6 + 16 * i as usize..][..16];
        let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        resource(&mut res, 3, i + 1, &ico[offset..offset + len]);
        group.extend(&entry[..12]);
        group.extend((i + 1).to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);
    resource(&mut res, 16, 1, &version_info());
    resource(&mut res, 24, 1, MANIFEST.as_bytes());
    let path = out.join("misymbols.res");
    fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    // Static DLL imports resolve from System32 only (no DLL planting).
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
