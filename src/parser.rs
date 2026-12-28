//! Splits a full name into given, middle and family parts.

use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::data::{
    COMPOUND_SURNAMES, GIVEN_NAME_PREFIXES, PARTICLES, PATRONYMIC_CONNECTORS, ROMANIZED_SURNAMES,
    SUFFIXES, THAI_TITLES, TITLES, TRIBE_PARTICLES, TURKIC_PATRONYMICS, VIETNAMESE_SURNAMES,
};
use crate::romanizer::{is_japanese_given_name, is_japanese_surname};

/// The order the parts of a name are written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NameOrder {
    /// Detect it from the script and the words.
    #[default]
    Auto,
    /// Given name first: "John Smith".
    GivenFirst,
    /// Family name first: "Tan Wei Ming", "山田 太郎", "Nguyễn Văn An".
    FamilyFirst,
}

/// A name split into its parts, still in the original script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedName {
    /// The given name, or names that belong together ("Abdul Rahman", "Wei Ming").
    pub given: String,
    /// Middle names.
    pub middle: Vec<String>,
    /// The family name, or the father's name when `patronymic` is true.
    pub family: Option<String>,
    /// Whether `family` is the father's name ("bin", "binti", "a/l", "s/o"…).
    pub patronymic: bool,
    /// The order the name was written in.
    pub order: NameOrder,
}

impl ParsedName {
    fn new(given: impl Into<String>) -> Self {
        Self {
            given: given.into(),
            middle: Vec::new(),
            family: None,
            patronymic: false,
            order: NameOrder::GivenFirst,
        }
    }

    fn family_first(given: impl Into<String>, middle: Vec<String>, family: Option<String>) -> Self {
        Self {
            middle,
            family,
            order: NameOrder::FamilyFirst,
            ..Self::new(given)
        }
    }
}

static NICKNAMES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\([^)]*\)|\[[^\]]*\]|"[^"]*"|“[^”]*”"#).unwrap());
static QUOTED_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^['‘][^'’\s]+['’]$").unwrap());
static MIDDLE_DOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[·・•‧･]\s*").unwrap());
static PART_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[·・•‧･,]\s*").unwrap());
static CJK_GIVEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{Han}\p{Hangul}\p{Hiragana}\p{Katakana}ー ]+$").unwrap());
static CJK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{Han}\p{Hangul}\p{Hiragana}\p{Katakana}]").unwrap());
static NOT_ROMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{Latin}\s\-'’.]").unwrap());
static VIETNAMESE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[ơưƠƯ\x{1EA0}-\x{1EB7}\x{1EBA}-\x{1ECB}\x{1ECE}-\x{1EF9}]").unwrap()
});
static SYLLABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:(?:ch|sh|zh|tsz|ts|sz|ng|hs|kh|th|ph|tr|gw|kw|[bcdfghjklmnpqrstvwxyz])[wy]?)?",
        r"[aeiouy][aeiouyw]{0,3}(?:ng|nh|ch|ck|n|m|p|t|k|c|h|r)?$|^(?:ng|m|tsz|sze)$",
    ))
    .unwrap()
});
static GLUED_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^.]+)\.(\p{L}.*)$").unwrap());
static SINGLE_CJK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{Han}\p{Hangul}]$").unwrap());
static EAST_SLAVIC_PATRONYMIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(ович|евич|ьич|овна|евна|ична|івна|ївна|ovich|evich|ovna|evna|ivna|ichna)$")
        .unwrap()
});
static UNSPACED_CJK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\p{Han}+|\p{Hangul}+)$").unwrap());

/// Splits a full name into given, middle and family parts, knowing about titles, suffixes,
/// family-name particles, patronymics and name order across many cultures.
#[derive(Debug, Clone, Copy, Default)]
pub struct NameParser;

impl NameParser {
    pub fn new() -> Self {
        Self
    }

    /// A name whose parts come from separate given-name and family-name fields: which part is
    /// the family name is not guessed. Titles and degrees are still removed, a family name
    /// written "bin Ismail" is a father's name, and a Chinese, Korean, Japanese or Vietnamese
    /// given name keeps all its syllables ("Wei Ming" with "Tan" is weiming.tan).
    pub fn parse_parts(&self, given: &str, family: &str) -> ParsedName {
        let given = part_tokens(given);
        let family = part_tokens(family);

        if given.is_empty() {
            return ParsedName::new(family.join(" "));
        }

        // "bin Ismail", "a/l Muthu" in the family-name field.
        if family.first().is_some_and(|t| is_connector(t)) {
            let father = father_name(family[1..].to_vec());
            let (first, middle) = take_given(&given);
            let mut parsed = ParsedName {
                middle,
                ..ParsedName::new(first)
            };
            if !father.is_empty() {
                parsed.family = Some(father.join(" "));
                parsed.patronymic = true;
            }
            return parsed;
        }

        if !family.is_empty() {
            let mut tokens = vec![family.join(" ")];
            tokens.extend(given.iter().cloned());

            if CJK_GIVEN.is_match(&given.join(" ")) {
                return parse_family_first(tokens);
            }

            if family.len() == 1
                && let Some(parsed) = parse_romanized_east_asian(&tokens)
                && parsed.order == NameOrder::FamilyFirst
            {
                return parsed;
            }
        }

        let (first, middle) = take_given(&given);
        ParsedName {
            middle,
            family: (!family.is_empty()).then(|| family.join(" ")),
            ..ParsedName::new(first)
        }
    }

    pub fn parse(&self, name: &str, order: NameOrder) -> ParsedName {
        let mut order = order;
        let mut name = clean(name);

        // "John·Smith" / "ジョン・スミス": a foreign name written in CJK, always given name first.
        if MIDDLE_DOT.is_match(&name) {
            name = MIDDLE_DOT.replace_all(&name, " ").trim().to_string();
            if order == NameOrder::Auto {
                order = NameOrder::GivenFirst;
            }
        }

        let (name, reordered) = resolve_comma(&name);
        if reordered && order == NameOrder::Auto {
            order = NameOrder::GivenFirst;
        }

        let tokens = strip_trailing_connectors(strip_suffixes(strip_titles(tokenize(&name)), 2));
        if tokens.is_empty() {
            return ParsedName::new("");
        }

        if order == NameOrder::Auto {
            if let Some(parsed) = parse_romanized_east_asian(&tokens) {
                return parsed;
            }

            // "Иванов Иван Иванович": Russian, Ukrainian and Belarusian forms put the family name
            // first when the patronymic comes last.
            if tokens.len() == 3
                && EAST_SLAVIC_PATRONYMIC.is_match(&tokens[2])
                && !EAST_SLAVIC_PATRONYMIC.is_match(&tokens[1])
            {
                return ParsedName::family_first(
                    tokens[1].clone(),
                    vec![tokens[2].clone()],
                    Some(tokens[0].clone()),
                );
            }

            order = detect_order(&tokens);
        }

        if order == NameOrder::FamilyFirst {
            parse_family_first(tokens)
        } else {
            parse_given_first(tokens)
        }
    }
}

fn clean(name: &str) -> String {
    let name: String = name.nfc().collect();
    // Nicknames: Robert "Bob" Smith, Robert (Bob) Smith, Robert 'Bob' Smith.
    let name = NICKNAMES.replace_all(&name, " ");
    // Every kind of whitespace (including the ideographic space U+3000) becomes one space.
    name.split_whitespace()
        .filter(|word| !QUOTED_WORD.is_match(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Smith, John" becomes "John Smith"; "John Smith, PhD" drops the suffix.
fn resolve_comma(name: &str) -> (String, bool) {
    if !name.contains(',') {
        return (name.to_string(), false);
    }

    let parts: Vec<&str> = name
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && !is_all_suffixes(part))
        .collect();

    if parts.len() == 2 {
        return (format!("{} {}", parts[1], parts[0]), true);
    }

    (parts.join(" "), false)
}

fn is_all_suffixes(part: &str) -> bool {
    part.split(' ')
        .all(|word| SUFFIXES.contains(&key(word, false).as_str()))
}

fn tokenize(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();

    for (i, token) in name.split(' ').enumerate() {
        let mut token = token;

        // A title written without a space: "Dr.John", "Hj.Ahmad", "นายสมชาย".
        if let Some(glued) = GLUED_TITLE
            .captures(token)
            .filter(|c| TITLES.contains(&key(&c[1], false).as_str()))
        {
            tokens.push(format!("{}.", &glued[1]));
            token = &token[glued.get(2).map_or(0, |m| m.start())..];
        } else if i == 0
            && let Some(title) = THAI_TITLES.iter().find(|t| token.starts_with(**t))
            && token.chars().count() - title.chars().count() >= 2
        {
            tokens.push(title.to_string());
            token = &token[title.len()..];
        }

        if !key(token, false).is_empty() {
            tokens.push(token.to_string());
        }
    }

    tokens
}

fn strip_titles(mut tokens: Vec<String>) -> Vec<String> {
    let mut stripped = true;

    while stripped && tokens.len() > 1 {
        stripped = false;
        let keys: Vec<String> = tokens.iter().take(3).map(|t| key(t, false)).collect();

        for title in TITLES {
            let words = title.split(' ').count();
            if tokens.len() <= words || words > keys.len() {
                continue;
            }

            if keys[..words].join(" ") == *title {
                tokens.drain(..words);
                stripped = true;
                break;
            }
        }
    }

    tokens
}

/// "John Smith Jr" becomes "John Smith"; a name is never cut below two words.
/// "John Smith Jr" becomes "John Smith"; a name is never cut below `keep` words.
fn strip_suffixes(mut tokens: Vec<String>, keep: usize) -> Vec<String> {
    while tokens.len() > keep && SUFFIXES.contains(&key(&tokens[tokens.len() - 1], false).as_str())
    {
        tokens.pop();
    }
    tokens
}

/// One form field's words, without titles, degrees and a trailing "bin".
fn part_tokens(part: &str) -> Vec<String> {
    let part = PART_SEPARATOR
        .replace_all(&clean(part), " ")
        .trim()
        .to_string();
    strip_trailing_connectors(strip_suffixes(strip_titles(tokenize(&part)), 1))
}

/// "Ahmad Ismail bin" (an unfinished form field) becomes "Ahmad Ismail".
fn strip_trailing_connectors(mut tokens: Vec<String>) -> Vec<String> {
    // "Wang Bin", "Li Bin": a Chinese given name, not a connector.
    if tokens.len() == 2 && ROMANIZED_SURNAMES.contains(&fold(&tokens[0]).as_str()) {
        return tokens;
    }

    while tokens.len() > 1 && is_connector(&tokens[tokens.len() - 1]) {
        tokens.pop();
    }
    tokens
}

fn is_connector(token: &str) -> bool {
    PATRONYMIC_CONNECTORS.contains(&key(token, true).as_str())
}

fn detect_order(tokens: &[String]) -> NameOrder {
    // Chinese, Japanese and Korean put the family name first.
    if CJK.is_match(&tokens[0]) {
        return NameOrder::FamilyFirst;
    }

    // Vietnamese: letters only Vietnamese uses, except ẹ and ọ, which Yoruba uses too.
    if tokens.len() > 1 && has_vietnamese_letters(tokens) {
        return NameOrder::FamilyFirst;
    }

    NameOrder::GivenFirst
}

/// Chinese, Korean and Vietnamese names written in plain Latin letters: "Tan Wei Ming",
/// "Lee Kuan Yew", "Kim Min-jun", "Nguyen Van An", and the Malaysian and Singaporean habit
/// of an English name in front: "Jason Tan Wei Ming".
fn parse_romanized_east_asian(tokens: &[String]) -> Option<ParsedName> {
    if tokens.len() < 2 || NOT_ROMAN.is_match(&tokens.join(" ")) {
        return None;
    }

    // "Ahmad bin Ali" is Malay; "Wang Bin" is Chinese (Bin is a given name).
    if tokens[1..tokens.len() - 1].iter().any(|t| is_connector(t)) {
        return None;
    }

    let keys: Vec<String> = tokens.iter().map(|t| fold(t)).collect();
    let is = |list: &[&str], key: &str| list.contains(&key);

    // Vietnamese: family name, middle names, then the given name. Recognised by a Vietnamese
    // surname, or by the middle names Văn and Thị after any surname.
    let vietnamese_middle = tokens.len() > 2
        && (keys[1] == "van" || keys[1] == "thi")
        && (is(ROMANIZED_SURNAMES, &keys[0]) || is(VIETNAMESE_SURNAMES, &keys[0]));
    if (is(VIETNAMESE_SURNAMES, &keys[0]) || vietnamese_middle) && all_syllables(&tokens[1..]) {
        return Some(parse_family_first(tokens.to_vec()));
    }

    // Letters only Vietnamese uses: leave it to the Vietnamese rule in detect_order().
    if has_vietnamese_letters(tokens) {
        return None;
    }

    // Only syllables may follow the family name: check once, not again after every candidate.
    let last_other = tokens
        .iter()
        .rposition(|t| !all_syllables(std::slice::from_ref(t)))
        .unwrap_or(0);

    for (i, key) in keys.iter().enumerate().skip(last_other) {
        let rest = &tokens[i + 1..];
        if rest.is_empty() || !is(ROMANIZED_SURNAMES, key) {
            continue;
        }

        // "Tan Wei Ming": the given name is every syllable after the family name.
        if i == 0 {
            return Some(ParsedName::family_first(
                rest.join(" "),
                Vec::new(),
                Some(tokens[0].clone()),
            ));
        }

        // "Jason Tan Wei Ming": English given name, family name, Chinese given name as a middle name.
        let mut middle = tokens[1..i].to_vec();
        middle.push(rest.join(" "));
        return Some(ParsedName {
            middle,
            family: Some(tokens[i].clone()),
            ..ParsedName::new(tokens[0].clone())
        });
    }

    None
}

/// Whether every word is a single Chinese, Korean or Vietnamese syllable in Latin letters.
fn all_syllables(tokens: &[String]) -> bool {
    !tokens.is_empty()
        && tokens.iter().all(|token| {
            token
                .split(['-', '\'', '’'])
                .filter(|part| !part.is_empty())
                .all(|part| SYLLABLE.is_match(&fold(part)))
        })
}

fn has_vietnamese_letters(tokens: &[String]) -> bool {
    VIETNAMESE.is_match(&tokens.join(" "))
}

/// Family Middle Given: "Nguyễn Văn An", "山田 太郎", "王小明", "김민준".
fn parse_family_first(mut tokens: Vec<String>) -> ParsedName {
    if tokens.len() == 1 {
        return split_unspaced_cjk(&tokens[0]);
    }

    let family = tokens.remove(0);

    // "王 小 明", "김 민 준": a given name written one character at a time.
    if tokens.len() > 1 && tokens.iter().all(|t| SINGLE_CJK.is_match(t)) {
        return ParsedName::family_first(tokens.concat(), Vec::new(), Some(family));
    }

    let given = tokens.pop().unwrap_or_default();

    ParsedName::family_first(given, tokens, Some(family))
}

/// "王小明" → 王 + 小明, "欧阳娜娜" → 欧阳 + 娜娜. Only Chinese characters and Hangul are split:
/// Japanese surnames vary in length, so Japanese names need a space between the parts.
fn split_unspaced_cjk(token: &str) -> ParsedName {
    let chars: Vec<char> = token.chars().collect();
    let length = chars.len();

    // "山田太郎", "佐藤健": a known Japanese surname, followed by a known given name or at least two characters.
    for surname_length in [3, 2] {
        if length > surname_length {
            let surname: String = chars[..surname_length].iter().collect();
            let given: String = chars[surname_length..].iter().collect();
            if is_japanese_surname(&surname)
                && (is_japanese_given_name(&given) || length - surname_length >= 2)
            {
                return ParsedName::family_first(given, Vec::new(), Some(surname));
            }
        }
    }

    if !(2..=4).contains(&length) || !UNSPACED_CJK.is_match(token) {
        return ParsedName::family_first(token, Vec::new(), None);
    }

    let prefix: String = chars[..2].iter().collect();
    let surname = if length > 2 && COMPOUND_SURNAMES.contains(&prefix.as_str()) {
        2
    } else {
        1
    };

    ParsedName::family_first(
        chars[surname..].iter().collect::<String>(),
        Vec::new(),
        Some(chars[..surname].iter().collect()),
    )
}

/// Given Middle Family: "José María García", "Ludwig van Beethoven", "Ahmad bin Abdullah".
fn parse_given_first(tokens: Vec<String>) -> ParsedName {
    let count = tokens.len();

    for i in 1..count.saturating_sub(1) {
        if is_connector(&tokens[i]) {
            let (given, middle) = take_given(&tokens[..i]);
            return ParsedName {
                middle,
                family: Some(father_name(tokens[i + 1..].to_vec()).join(" ")),
                patronymic: true,
                ..ParsedName::new(given)
            };
        }
    }

    if count == 1 {
        return ParsedName::new(tokens[0].clone());
    }

    // The family name is the last word plus any particles before it, leaving at least one given name.
    let mut start = count - 1;
    while start > 1 && PARTICLES.contains(&key(&tokens[start - 1], false).as_str()) {
        start -= 1;
    }

    let (given, middle) = take_given(&tokens[..start]);
    ParsedName {
        middle: without_turkic_patronymic(middle),
        family: Some(tokens[start..].join(" ")),
        ..ParsedName::new(given)
    }
}

/// The father's name after "bin", "binti", "a/l"…, without titles, and without the grandfather's
/// or tribe name that may follow: "bin Ali bin Abu Bakar" is Ali, "bin Salman Al Saud" is Salman.
fn father_name(tokens: Vec<String>) -> Vec<String> {
    let mut tokens = strip_titles(tokens);
    if let Some(end) = (1..tokens.len()).find(|&i| {
        is_connector(&tokens[i]) || TRIBE_PARTICLES.contains(&key(&tokens[i], false).as_str())
    }) {
        tokens.truncate(end);
    }
    tokens
}

/// In "İlham Heydər oğlu Əliyev", "Heydər oğlu" (son of Heydər) is the patronymic, not a middle name.
fn without_turkic_patronymic(mut middle: Vec<String>) -> Vec<String> {
    if let Some(i) =
        (1..middle.len()).find(|&i| TURKIC_PATRONYMICS.contains(&key(&middle[i], false).as_str()))
    {
        middle.drain(i - 1..=i);
    }
    middle
}

/// The given name and the middle names. "Abdul Rahman Yaacob": "Abdul Rahman" is one given name.
fn take_given(tokens: &[String]) -> (String, Vec<String>) {
    let mut given = tokens[0].clone();
    let mut rest = &tokens[1..];

    if !rest.is_empty() && GIVEN_NAME_PREFIXES.contains(&key(&given, false).as_str()) {
        given = format!("{given} {}", rest[0]);
        rest = &rest[1..];
    }

    (given, rest.to_vec())
}

/// Lowercase ASCII letters only: "Lê" → "le", "Văn" → "van".
pub(crate) fn fold(word: &str) -> String {
    any_ascii::any_ascii(word)
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The word lowercased, without anything but letters and digits (and slashes when asked).
fn key(word: &str, keep_slash: bool) -> String {
    static NOT_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap());
    static NOT_KEY_OR_SLASH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}/]+").unwrap());

    if word.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return word.to_ascii_lowercase();
    }
    let pattern = if keep_slash {
        &NOT_KEY_OR_SLASH
    } else {
        &NOT_KEY
    };
    pattern.replace_all(word, "").to_lowercase()
}
