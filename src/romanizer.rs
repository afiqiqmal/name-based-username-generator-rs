//! Turns a name part in any script into lowercase ASCII letters and digits.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::data::{
    ARMENIAN, CANTONESE_SURNAMES, COMMON_NAMES, CYRILLIC, HOKKIEN_SURNAMES, JAPANESE_GIVEN,
    JAPANESE_SURNAMES, KOREAN_SURNAMES, LATIN_EXTRA, UKRAINIAN,
};

static COMMON: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    COMMON_NAMES
        .iter()
        .map(|&(name, latin)| (normalize_abjad(name), latin))
        .collect()
});

/// Superscript, circled and other such numbers, which the PHP package leaves out. Fractions and
/// the numbers it does spell ("½", "⑴") are kept.
static OTHER_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"[\p{No}--[\x{BC}-\x{BE}\x{9F4}-\x{9F9}\x{B72}-\x{B77}\x{C78}-\x{C7E}\x{D70}-\x{D78}",
        r"\x{1369}-\x{137C}\x{2150}-\x{215F}\x{2189}\x{2474}-\x{249B}\x{10A7D}\x{10A9D}\x{11C6C}",
        r"\x{11FD4}\x{1F100}-\x{1F10A}]]",
    ))
    .unwrap()
});

static KOREAN: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| KOREAN_SURNAMES.iter().copied().collect());

/// Japanese readings of common surnames and given names in kanji: 佐藤 is "sato", not "zuoteng".
static JAPANESE_SURNAME: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| JAPANESE_SURNAMES.iter().copied().collect());
static JAPANESE_GIVEN_NAME: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| JAPANESE_GIVEN.iter().copied().collect());

static HOKKIEN: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| HOKKIEN_SURNAMES.iter().copied().collect());
static CANTONESE: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| CANTONESE_SURNAMES.iter().copied().collect());

/// How Chinese surnames written in Chinese characters are spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChineseDialect {
    /// Mandarin pinyin: 陈 is "chen", 黄 "huang".
    #[default]
    Mandarin,
    /// As Hokkien speakers in Malaysia and Singapore spell them: 陈 is "tan", 黄 "ng", 林 "lim".
    Hokkien,
    /// As Cantonese speakers in Malaysia and Singapore spell them: 陈 is "chan", 黄 "wong", 林 "lam".
    Cantonese,
}

pub(crate) fn is_japanese_surname(word: &str) -> bool {
    JAPANESE_SURNAME.contains_key(word)
}

pub(crate) fn is_japanese_given_name(word: &str) -> bool {
    JAPANESE_GIVEN_NAME.contains_key(word)
}

static CYRILLIC_MAP: LazyLock<HashMap<char, &'static str>> = LazyLock::new(|| char_map(CYRILLIC));
static UKRAINIAN_MAP: LazyLock<HashMap<char, &'static str>> = LazyLock::new(|| char_map(UKRAINIAN));
/// Letters ICU leaves out, spelt as in the PHP package: Azerbaijani Əliyev is "aliyev".
static LATIN_EXTRA_MAP: LazyLock<HashMap<char, &'static str>> =
    LazyLock::new(|| char_map(LATIN_EXTRA));
/// Arabic, Persian, Urdu and Hebrew letters spelt one by one, as ICU spells them in the PHP
/// package. Most names in these scripts are found in COMMON_NAMES first.
const ABJAD: &[(&str, &str)] = &[
    ("ء", ""),
    ("آ", "a"),
    ("أ", "a"),
    ("ؤ", "w"),
    ("إ", "a"),
    ("ئ", "y"),
    ("ا", "a"),
    ("ب", "b"),
    ("ة", "t"),
    ("ت", "t"),
    ("ث", "th"),
    ("ج", "j"),
    ("ح", "h"),
    ("خ", "kh"),
    ("د", "d"),
    ("ذ", "dh"),
    ("ر", "r"),
    ("ز", "z"),
    ("س", "s"),
    ("ش", "sh"),
    ("ص", "s"),
    ("ض", "d"),
    ("ط", "t"),
    ("ظ", "z"),
    ("ع", ""),
    ("غ", "gh"),
    ("ف", "f"),
    ("ق", "q"),
    ("ك", "k"),
    ("ل", "l"),
    ("م", "m"),
    ("ن", "n"),
    ("ه", "h"),
    ("و", "w"),
    ("ى", "y"),
    ("ي", "y"),
    ("پ", "p"),
    ("چ", "ch"),
    ("ژ", "zh"),
    ("گ", "g"),
    ("ک", "k"),
    ("ی", "y"),
    ("ے", "ai"),
    ("ٹ", "t"),
    ("ڈ", "d"),
    ("ڑ", "r"),
    ("ں", ""),
    ("ھ", ""),
    ("ہ", "h"),
    ("ۃ", "h"),
    ("ۀ", "h"),
    ("א", ""),
    ("ב", "b"),
    ("ג", "g"),
    ("ד", "d"),
    ("ה", "h"),
    ("ו", "w"),
    ("ז", "z"),
    ("ח", "h"),
    ("ט", "t"),
    ("י", "y"),
    ("ך", "k"),
    ("כ", "k"),
    ("ל", "l"),
    ("ם", "m"),
    ("מ", "m"),
    ("ן", "n"),
    ("נ", "n"),
    ("ס", "s"),
    ("ע", ""),
    ("ף", "p"),
    ("פ", "p"),
    ("ץ", "z"),
    ("צ", "z"),
    ("ק", "q"),
    ("ר", "r"),
    ("ש", "s"),
    ("ת", "t"),
];
static ABJAD_MAP: LazyLock<HashMap<char, &'static str>> = LazyLock::new(|| char_map(ABJAD));
static ARMENIAN_MAP: LazyLock<HashMap<char, &'static str>> =
    LazyLock::new(|| char_map(&ARMENIAN[1..]));

fn char_map(pairs: &[(&str, &'static str)]) -> HashMap<char, &'static str> {
    pairs
        .iter()
        .filter_map(|&(from, to)| {
            let mut chars = from.chars();
            let c = chars.next()?;
            chars.next().is_none().then_some((c, to))
        })
        .collect()
}

/// Turns a name part in any script into lowercase ASCII letters and digits.
pub fn romanize(text: &str) -> String {
    if let Some(known) = common_name(text) {
        return known.to_string();
    }

    text.split(|c: char| c.is_whitespace() || c == '-' || c == '‐')
        .filter(|word| !word.is_empty())
        .map(romanize_word)
        .collect()
}

/// Like [`romanize`], with Korean surnames in their customary spelling (김 is "kim", not "gim")
/// and common Japanese surnames in kanji read as Japanese (山田 is "yamada").
pub fn romanize_family(family: &str) -> String {
    romanize_family_in(family, ChineseDialect::Mandarin)
}

/// Like [`romanize_family`], with Chinese surnames in the given dialect (陈 is "tan" in Hokkien).
pub fn romanize_family_in(family: &str, dialect: ChineseDialect) -> String {
    let dialectal = match dialect {
        ChineseDialect::Mandarin => None,
        ChineseDialect::Hokkien => HOKKIEN.get(family),
        ChineseDialect::Cantonese => CANTONESE.get(family),
    };
    match KOREAN
        .get(family)
        .or_else(|| JAPANESE_SURNAME.get(family))
        .or(dialectal)
    {
        Some(latin) => latin.to_string(),
        None => romanize(family),
    }
}

/// A given name, read as Japanese after a Japanese surname in kanji.
pub(crate) fn romanize_given(given: &str, family: Option<&str>) -> String {
    match JAPANESE_GIVEN_NAME.get(given) {
        Some(latin) if family.is_some_and(is_japanese_surname) => latin.to_string(),
        _ => romanize(given),
    }
}

fn romanize_word(word: &str) -> String {
    if let Some(known) = common_name(word) {
        return known.to_string();
    }

    let word: &str = &OTHER_NUMBER.replace_all(word, "");
    let script =
        |range: std::ops::RangeInclusive<u32>| word.chars().any(|c| range.contains(&(c as u32)));

    if script(0x0400..=0x052F) {
        return romanize_cyrillic(word);
    }
    if script(0x0530..=0x058F) {
        return romanize_armenian(word);
    }
    if script(0x0370..=0x03FF) || script(0x1F00..=0x1FFF) {
        return romanize_greek(word);
    }
    if script(0x0E00..=0x0E7F) {
        return latin_only(&crate::thai::romanize(word));
    }
    if let Some(latin) = crate::indic::romanize(word) {
        return latin;
    }

    // Japanese long vowels are written single in names: さとう is "sato", ゆうき is "yuki" (いのうえ stays "inoue").
    if let Some(latin) = crate::kana::romanize(word) {
        return shorten_long_vowels(&latin_only(&latin));
    }

    // Letters and digits only: any_ascii would spell an emoji out ("🎉" is "tada").
    let latin: String = word
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(
            |c| match LATIN_EXTRA_MAP.get(&c).or_else(|| ABJAD_MAP.get(&c)) {
                Some(latin) => latin,
                None => any_ascii::any_ascii_char(c),
            },
        )
        .collect();
    latin_only(&latin)
}

fn romanize_cyrillic(word: &str) -> String {
    let mut word = word.to_lowercase();
    let ukrainian = word.contains(['і', 'ї', 'є', 'ґ']);

    // Дмитрий is "dmitry" and Достоевский "dostoevsky", not "dmitriy".
    if word.ends_with("ий") || word.ends_with("ый") {
        word.truncate(word.len() - "ий".len());
        word.push('y');
    }

    let mut latin = String::new();
    for c in word.chars() {
        let mapped = ukrainian
            .then(|| UKRAINIAN_MAP.get(&c))
            .flatten()
            .or_else(|| CYRILLIC_MAP.get(&c));
        match mapped {
            Some(m) => latin.push_str(m),
            None => latin.push_str(any_ascii::any_ascii_char(c)),
        }
    }

    latin_only(&latin)
}

fn romanize_armenian(word: &str) -> String {
    let chars: Vec<char> = word.to_lowercase().chars().collect();
    let mut latin = String::new();

    for (i, &c) in chars.iter().enumerate() {
        let next = chars.get(i + 1).copied();
        // Initial ե and ո are pronounced "ye" and "vo": Երևան is Yerevan.
        if i == 0 && c == 'ե' {
            latin.push('y');
        } else if i == 0 && c == 'ո' && next != Some('ւ') {
            latin.push('v');
        }

        if c == 'ո' && next == Some('ւ') {
            latin.push('u');
        } else if c == 'ւ' && i > 0 && chars[i - 1] == 'ո' {
            continue;
        } else if let Some(m) = ARMENIAN_MAP.get(&c) {
            latin.push_str(m);
        }
    }

    latin_only(&latin)
}

/// Greek in the UNGEGN/ELOT 743 romanization: Γιώργος is "giorgos", Ευάγγελος "evangelos".
fn romanize_greek(word: &str) -> String {
    // Keep the diaeresis (it stops two vowels forming one sound); drop the other accents.
    let chars: Vec<char> = word
        .to_lowercase()
        .nfd()
        .filter(|&c| {
            c == '\u{0308}'
                || !('\u{0300}'..='\u{036F}').contains(&c) && c != '\u{0342}' && c != '\u{0345}'
        })
        .collect();
    let at = |i: usize| chars.get(i).copied();
    let voiceless = |c: Option<char>| {
        matches!(
            c,
            Some('θ' | 'κ' | 'ξ' | 'π' | 'σ' | 'ς' | 'τ' | 'φ' | 'χ' | 'ψ')
        )
    };

    let mut latin = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = at(i + 1);
        let diphthong = next == Some('υ') && at(i + 2) != Some('\u{0308}');

        match c {
            'μ' if next == Some('π') && i == 0 => {
                latin.push('b');
                i += 1;
            }
            'γ' if matches!(next, Some('γ' | 'κ' | 'ξ' | 'χ')) => latin.push('n'),
            'α' | 'ε' | 'η' if diphthong => {
                latin.push(match c {
                    'α' => 'a',
                    'ε' => 'e',
                    _ => 'i',
                });
                latin.push(if voiceless(at(i + 2)) { 'f' } else { 'v' });
                i += 1;
            }
            'ο' if diphthong => {
                latin.push_str("ou");
                i += 1;
            }
            _ => latin.push_str(match c {
                'α' => "a",
                'β' => "v",
                'γ' => "g",
                'δ' => "d",
                'ε' => "e",
                'ζ' => "z",
                'η' | 'ι' => "i",
                'θ' => "th",
                'κ' => "k",
                'λ' => "l",
                'μ' => "m",
                'ν' => "n",
                'ξ' => "x",
                'ο' | 'ω' => "o",
                'π' => "p",
                'ρ' => "r",
                'σ' | 'ς' => "s",
                'τ' => "t",
                'υ' => "y",
                'φ' => "f",
                'χ' => "ch",
                'ψ' => "ps",
                _ => "",
            }),
        }
        i += 1;
    }

    latin
}

/// さとう "satou" is "sato", ゆうき "yuuki" is "yuki", but いのうえ "inoue" keeps its vowels.
fn shorten_long_vowels(latin: &str) -> String {
    let bytes = latin.as_bytes();
    let mut out = String::with_capacity(latin.len());
    let mut i = 0;

    while i < bytes.len() {
        let pair = (bytes[i], bytes.get(i + 1).copied());
        let vowel_follows = matches!(bytes.get(i + 2), Some(b'a' | b'e' | b'i' | b'o' | b'u'));
        match pair {
            (b'o', Some(b'u' | b'o')) | (b'u', Some(b'u')) if !vowel_follows => {
                out.push(bytes[i] as char);
                i += 2;
            }
            _ => {
                out.push(bytes[i] as char);
                i += 1;
            }
        }
    }

    out
}

pub(crate) fn latin_only(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn common_name(text: &str) -> Option<&'static str> {
    COMMON.get(&normalize_abjad(text)).copied()
}

/// Removes vowel marks and unifies letter variants, so spelling variants of one name match.
fn normalize_abjad(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|&c| !matches!(c as u32, 0x0591..=0x05C7 | 0x064B..=0x065F | 0x0670 | 0x0640))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ى' | 'ی' => 'ي',
            'ک' => 'ك',
            'ۀ' | 'ة' => 'ه',
            other => other,
        })
        .collect()
}
