//! Generates usernames from a person's real name.

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use crate::data::{DEFAULT_PATRONYMIC_PATTERNS, DEFAULT_PATTERNS, DEFAULT_RESERVED, NAME_PREFIXES};
use crate::parser::{NameOrder, NameParser, ParsedName};
use crate::romanizer::{romanize, romanize_family};

/// What goes where a pattern has `{sep}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Separator {
    /// `johnsmith`
    #[default]
    None,
    /// `john.smith`
    Dot,
    /// `john_smith`
    Underscore,
    /// `john-smith`
    Hyphen,
}

impl Separator {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Dot => ".",
            Self::Underscore => "_",
            Self::Hyphen => "-",
        }
    }
}

/// A name to generate usernames for: a full name, or its parts from separate form fields.
///
/// ```
/// use name_based_username_generator::{Name, UsernameGenerator};
///
/// let generator = UsernameGenerator::new();
///
/// assert_eq!(generator.generate("Ahmad Hakim bin Ismail").unwrap(), "ahmadhakim");
/// assert_eq!(generator.generate(Name::parts("László", "Nagy")).unwrap(), "laszlonagy");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name<'a> {
    /// A full name in one string: its parts are detected.
    Full(&'a str),
    /// The given name and the family name from separate fields: which is the family name is not
    /// guessed. Either may be empty.
    Parts {
        /// The given names: "Ahmad Hakim", "Wei Ming".
        given: &'a str,
        /// The family name, or the father's name written "bin Ismail".
        family: &'a str,
    },
}

impl<'a> Name<'a> {
    /// The given name and the family name from separate fields.
    pub fn parts(given: &'a str, family: &'a str) -> Self {
        Self::Parts { given, family }
    }
}

impl<'a> From<&'a str> for Name<'a> {
    fn from(name: &'a str) -> Self {
        Self::Full(name)
    }
}

impl<'a> From<&'a String> for Name<'a> {
    fn from(name: &'a String) -> Self {
        Self::Full(name)
    }
}

impl fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full(name) => f.write_str(name),
            Self::Parts { given, family } => f.write_str(format!("{given} {family}").trim()),
        }
    }
}

/// Every candidate within the attempt limit was taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsernameUnavailable {
    /// The name usernames were generated for.
    pub name: String,
    /// How many candidates were checked.
    pub attempts: usize,
}

impl fmt::Display for UsernameUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "No available username for \"{}\" after {} attempts.",
            self.name, self.attempts
        )
    }
}

impl std::error::Error for UsernameUnavailable {}

type Taken = Arc<dyn Fn(&str) -> bool + Send + Sync>;
type TakenIn = Arc<dyn Fn(&[String]) -> HashSet<String> + Send + Sync>;

/// How many candidates one batch availability check receives.
const BATCH_SIZE: usize = 10;

const PLACEHOLDERS: [&str; 8] = ["first", "last", "middle", "f", "l", "m", "initials", "sep"];

/// Generates usernames from a person's real name.
///
/// ```
/// use name_based_username_generator::{Separator, UsernameGenerator};
///
/// let generator = UsernameGenerator::new().separator(Separator::Dot);
///
/// assert_eq!(generator.generate("Ahmad Hakim bin Ismail").unwrap(), "ahmad.hakim");
/// assert_eq!(generator.generate("Tan Wei Ming").unwrap(), "weiming.tan");
/// assert_eq!(generator.generate("김민준").unwrap(), "minjun.kim");
/// ```
#[derive(Clone)]
pub struct UsernameGenerator {
    patterns: Vec<String>,
    patronymic_patterns: Vec<String>,
    reserved: Vec<String>,
    separator: Separator,
    min_length: usize,
    max_length: usize,
    max_attempts: usize,
    fallback: String,
    skip_name_prefixes: bool,
    order: NameOrder,
    seed: Option<u64>,
    taken: Option<Taken>,
    taken_in: Option<TakenIn>,
}

impl Default for UsernameGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for UsernameGenerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UsernameGenerator")
            .field("patterns", &self.patterns)
            .field("patronymic_patterns", &self.patronymic_patterns)
            .field("separator", &self.separator)
            .field("min_length", &self.min_length)
            .field("max_length", &self.max_length)
            .field("max_attempts", &self.max_attempts)
            .field("fallback", &self.fallback)
            .field("skip_name_prefixes", &self.skip_name_prefixes)
            .field("order", &self.order)
            .field("taken", &self.taken.is_some())
            .field("taken_in", &self.taken_in.is_some())
            .finish_non_exhaustive()
    }
}

impl UsernameGenerator {
    /// The patterns tried in order for most names.
    pub const DEFAULT_PATTERNS: &'static [&'static str] = DEFAULT_PATTERNS;
    /// For names with "bin", "binti", "a/l", "s/o"…: what follows is the father's name, so the
    /// person's own given names come first ("Ahmad Hakim bin Ismail" → ahmad.hakim).
    pub const DEFAULT_PATRONYMIC_PATTERNS: &'static [&'static str] = DEFAULT_PATRONYMIC_PATTERNS;
    /// Usernames never generated unless [`reserved`](Self::reserved) replaces the list.
    pub const DEFAULT_RESERVED: &'static [&'static str] = DEFAULT_RESERVED;
    /// Malay and Muslim name prefixes and hereditary titles left out by
    /// [`skip_name_prefixes`](Self::skip_name_prefixes).
    pub const NAME_PREFIXES: &'static [&'static str] = NAME_PREFIXES;

    pub fn new() -> Self {
        let owned = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        Self {
            patterns: owned(DEFAULT_PATTERNS),
            patronymic_patterns: owned(DEFAULT_PATRONYMIC_PATTERNS),
            reserved: owned(DEFAULT_RESERVED),
            separator: Separator::None,
            min_length: 3,
            max_length: 20,
            max_attempts: 100,
            fallback: "user".to_string(),
            skip_name_prefixes: false,
            order: NameOrder::Auto,
            seed: None,
            taken: None,
            taken_in: None,
        }
    }

    /// Turns the part of an email address before the @ into a name: "john.smith+news@x.com" → "John Smith".
    pub fn name_from_email(email: &str) -> String {
        let local = email.trim().split('@').next().unwrap_or("");
        let local = local.split('+').next().unwrap_or("");

        local
            .split(|c: char| matches!(c, '.' | '_' | '-') || c.is_ascii_digit())
            .filter(|word| !word.is_empty())
            .map(|word| {
                let word = word.to_ascii_lowercase();
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_ascii_uppercase().to_string() + chars.as_str()
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Placeholders: `{first}` `{last}` `{middle}` (all middle names, joined by the separator)
    /// `{f}` `{l}` `{m}` `{initials}` `{sep}`. A pattern is skipped when a placeholder it uses
    /// is empty for the name. Also used for patronymic names, unless
    /// [`patronymic_patterns`](Self::patronymic_patterns) is called afterwards.
    ///
    /// # Panics
    ///
    /// When the list is empty or a pattern has an unknown placeholder.
    pub fn patterns<S: AsRef<str>>(mut self, patterns: impl IntoIterator<Item = S>) -> Self {
        let patterns = checked_patterns(patterns);
        self.patronymic_patterns = patterns.clone();
        self.patterns = patterns;
        self
    }

    /// Patterns for names with "bin", "binti", "a/l", "s/o"…, where `{last}` is the father's name.
    ///
    /// # Panics
    ///
    /// When the list is empty or a pattern has an unknown placeholder.
    pub fn patronymic_patterns<S: AsRef<str>>(
        mut self,
        patterns: impl IntoIterator<Item = S>,
    ) -> Self {
        self.patronymic_patterns = checked_patterns(patterns);
        self
    }

    pub fn separator(mut self, separator: Separator) -> Self {
        self.separator = separator;
        self
    }

    /// The shortest and longest usernames to generate.
    ///
    /// # Panics
    ///
    /// When `min` is 0 or `max` is less than `min`.
    pub fn length(mut self, min: usize, max: usize) -> Self {
        assert!(min >= 1, "Minimum length must be at least 1; got {min}.");
        assert!(
            max >= min,
            "Maximum length ({max}) must not be less than minimum length ({min})."
        );
        self.min_length = min;
        self.max_length = max;
        self
    }

    /// # Panics
    ///
    /// When `length` is 0 or more than the maximum length.
    pub fn min_length(self, length: usize) -> Self {
        let max = self.max_length;
        self.length(length, max)
    }

    /// # Panics
    ///
    /// When `length` is less than the minimum length.
    pub fn max_length(self, length: usize) -> Self {
        let min = self.min_length;
        self.length(min, length)
    }

    /// How many candidates to check before giving up with [`UsernameUnavailable`].
    ///
    /// # Panics
    ///
    /// When `attempts` is 0.
    pub fn max_attempts(mut self, attempts: usize) -> Self {
        assert!(
            attempts >= 1,
            "Maximum attempts must be at least 1; got {attempts}."
        );
        self.max_attempts = attempts;
        self
    }

    /// Usernames that are never generated. Replaces the default list.
    pub fn reserved<S: AsRef<str>>(mut self, words: impl IntoIterator<Item = S>) -> Self {
        self.reserved = words
            .into_iter()
            .map(|w| w.as_ref().to_ascii_lowercase())
            .collect();
        self
    }

    /// The base used when nothing usable is left of the name (emoji, symbols only).
    ///
    /// # Panics
    ///
    /// When `base` has no letter or digit.
    pub fn fallback(mut self, base: &str) -> Self {
        let base = romanize(base);
        assert!(
            !base.is_empty(),
            "Fallback must contain at least one letter or digit."
        );
        self.fallback = base;
        self
    }

    /// Leave out prefixes such as Mohd, Muhammad, Wan, Nik, Syed and Tengku (see [`NAME_PREFIXES`](Self::NAME_PREFIXES)).
    pub fn skip_name_prefixes(mut self, skip: bool) -> Self {
        self.skip_name_prefixes = skip;
        self
    }

    pub fn order(mut self, order: NameOrder) -> Self {
        self.order = order;
        self
    }

    /// Makes the random numbers repeatable, for tests.
    pub fn seed(mut self, seed: u64) -> Self {
        self.seed = Some(seed);
        self
    }

    /// Tell the generator which usernames already exist, one at a time: return `true` when used.
    pub fn taken(mut self, taken: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        self.taken = Some(Arc::new(taken));
        self
    }

    /// Tell the generator which usernames already exist, up to ten at a time (one database
    /// query for ten candidates): return the given usernames that are already used.
    pub fn taken_in<I, S>(
        mut self,
        taken_in: impl Fn(&[String]) -> I + Send + Sync + 'static,
    ) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.taken_in = Some(Arc::new(move |candidates: &[String]| {
            taken_in(candidates)
                .into_iter()
                .map(|u| u.as_ref().to_ascii_lowercase())
                .collect()
        }));
        self
    }

    /// The name split into its parts.
    pub fn parse<'a>(&self, name: impl Into<Name<'a>>) -> ParsedName {
        let parsed = match name.into() {
            Name::Full(name) => NameParser.parse(name, self.order),
            Name::Parts { given, family } => NameParser.parse_parts(given, family),
        };
        if self.skip_name_prefixes {
            without_prefixes(parsed)
        } else {
            parsed
        }
    }

    /// The first available username for the name.
    pub fn generate<'a>(&self, name: impl Into<Name<'a>>) -> Result<String, UsernameUnavailable> {
        let name = name.into();
        self.suggest(name, 1)
            .pop()
            .ok_or_else(|| UsernameUnavailable {
                name: name.to_string(),
                attempts: self.max_attempts,
            })
    }

    /// Up to `count` available usernames for the name, best first.
    pub fn suggest<'a>(&self, name: impl Into<Name<'a>>, count: usize) -> Vec<String> {
        let mut suggestions = Vec::new();
        if count == 0 {
            return suggestions;
        }

        let size = if self.taken_in.is_some() {
            BATCH_SIZE
        } else {
            1
        };
        let mut list = self.candidates(name.into());
        let mut start = 0;

        loop {
            // Random candidates are made only when the earlier ones are all taken.
            while list.items.len() - start < size && self.add_random(&mut list) {}
            if start == list.items.len() {
                break;
            }

            let end = (start + size).min(list.items.len());
            let batch = &list.items[start..end];
            let used = self
                .taken_in
                .as_ref()
                .map(|taken_in| taken_in(batch))
                .unwrap_or_default();
            for candidate in batch {
                if used.contains(candidate)
                    || self.taken.as_ref().is_some_and(|taken| taken(candidate))
                {
                    continue;
                }
                suggestions.push(candidate.clone());
                if suggestions.len() == count {
                    return suggestions;
                }
            }
            start = end;
        }

        suggestions
    }

    /// Every acceptable candidate once, up to the attempt limit: the patterns first, then the
    /// best one with numbers added.
    fn candidates(&self, name: Name) -> Candidates {
        let parsed = self.parse(name);
        let values = self.values(&parsed);
        let mut list = Candidates {
            items: Vec::new(),
            seen: HashSet::new(),
            limit: self.max_attempts,
            base: String::new(),
            random: Random::new(self.seed),
            attempt: 0,
            shortfall: 0,
        };
        let mut base: Option<String> = None;

        let patterns = if parsed.patronymic {
            &self.patronymic_patterns
        } else {
            &self.patterns
        };
        for pattern in patterns {
            let Some(candidate) = self.render(pattern, &values) else {
                continue;
            };
            base.get_or_insert_with(|| candidate.clone());
            if self.acceptable(&candidate) {
                list.push(candidate);
            }
        }

        // A long name whose every pattern is too long: the best one, shortened.
        if let Some(best) = base.as_mut().filter(|_| list.items.is_empty()) {
            *best = cut(best, self.max_length);
            if self.acceptable(best) {
                list.push(best.clone());
            }
        }

        let base = base.unwrap_or_else(|| self.fallback.clone());

        for n in 1..=9 {
            let candidate = self.numbered(&base, &n.to_string());
            if self.acceptable(&candidate) {
                list.push(candidate);
            }
        }

        list.shortfall = self.min_length.saturating_sub(base.len());
        list.base = base;
        list
    }

    /// Adds the next random-number candidate. False when the attempts are used up.
    /// The numbers get one digit longer every ten tries, and long enough to reach the minimum length.
    fn add_random(&self, list: &mut Candidates) -> bool {
        while !list.full() && list.attempt < self.max_attempts {
            let digits = (2 + list.attempt / 10).max(list.shortfall).min(9) as u32;
            list.attempt += 1;
            let number = list
                .random
                .between(10u64.pow(digits - 1), 10u64.pow(digits) - 1);
            let candidate = self.numbered(&list.base, &number.to_string());
            if self.acceptable(&candidate) && list.push(candidate) {
                return true;
            }
        }
        false
    }

    fn values(&self, parsed: &ParsedName) -> Values {
        let first = romanize(&parsed.given);
        let last = parsed
            .family
            .as_deref()
            .map(romanize_family)
            .unwrap_or_default();
        let middles: Vec<String> = parsed
            .middle
            .iter()
            .map(|m| romanize(m))
            .filter(|m| !m.is_empty())
            .collect();
        let initial = |s: &str| s.get(..1).unwrap_or("").to_string();

        let initials = std::iter::once(&first)
            .chain(&middles)
            .chain(std::iter::once(&last))
            .map(|part| initial(part))
            .collect();

        Values {
            f: initial(&first),
            l: initial(&last),
            m: middles.first().map(|m| initial(m)).unwrap_or_default(),
            middle: middles.join(self.separator.as_str()),
            initials,
            first,
            last,
        }
    }

    /// The pattern filled in, or `None` when a placeholder it uses is empty for this name.
    fn render(&self, pattern: &str, values: &Values) -> Option<String> {
        let mut rendered = String::new();
        let mut rest = pattern;

        while let Some(open) = rest.find('{') {
            rendered.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else {
                rendered.push_str(&rest[open..]);
                rest = "";
                break;
            };
            let value = match &after[..close] {
                "sep" => self.separator.as_str(),
                "first" => &values.first,
                "last" => &values.last,
                "middle" => &values.middle,
                "f" => &values.f,
                "l" => &values.l,
                "m" => &values.m,
                "initials" => &values.initials,
                other => {
                    rendered.push('{');
                    rendered.push_str(other);
                    rendered.push('}');
                    rest = &after[close + 1..];
                    continue;
                }
            };
            if value.is_empty() && &after[..close] != "sep" {
                return None;
            }
            rendered.push_str(value);
            rest = &after[close + 1..];
        }
        rendered.push_str(rest);

        Some(clean(&rendered.to_ascii_lowercase())).filter(|c| !c.is_empty())
    }

    fn numbered(&self, base: &str, number: &str) -> String {
        cut(base, self.max_length.saturating_sub(number.len())) + number
    }

    fn acceptable(&self, candidate: &str) -> bool {
        (self.min_length..=self.max_length).contains(&candidate.len())
            && !self.reserved.iter().any(|r| r == candidate)
    }
}

struct Values {
    first: String,
    last: String,
    middle: String,
    f: String,
    l: String,
    m: String,
    initials: String,
}

struct Candidates {
    items: Vec<String>,
    seen: HashSet<String>,
    limit: usize,
    base: String,
    random: Random,
    attempt: usize,
    shortfall: usize,
}

impl Candidates {
    fn push(&mut self, candidate: String) -> bool {
        let added = !self.full() && self.seen.insert(candidate.clone());
        if added {
            self.items.push(candidate);
        }
        added
    }

    fn full(&self) -> bool {
        self.items.len() >= self.limit
    }
}

fn checked_patterns<S: AsRef<str>>(patterns: impl IntoIterator<Item = S>) -> Vec<String> {
    let patterns: Vec<String> = patterns
        .into_iter()
        .map(|p| p.as_ref().to_string())
        .collect();
    assert!(!patterns.is_empty(), "At least one pattern is required.");

    for pattern in &patterns {
        let mut rest = pattern.as_str();
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else { break };
            let placeholder = &after[..close];
            let is_word = !placeholder.is_empty()
                && placeholder.chars().all(|c| c.is_alphanumeric() || c == '_');
            assert!(
                !is_word || PLACEHOLDERS.contains(&placeholder),
                "Unknown placeholder \"{{{placeholder}}}\" in pattern \"{pattern}\"."
            );
            rest = &after[close + 1..];
        }
    }

    patterns
}

fn without_prefixes(parsed: ParsedName) -> ParsedName {
    let ParsedName {
        mut given,
        mut middle,
        mut family,
        patronymic,
        order,
    } = parsed;

    while !middle.is_empty() && is_name_prefix(&given) {
        given = middle.remove(0);
    }

    if patronymic && let Some(f) = family.as_mut() {
        let mut words: Vec<&str> = f.split(' ').collect();
        while words.len() > 1 && is_name_prefix(words[0]) {
            words.remove(0);
        }
        *f = words.join(" ");
    }

    ParsedName {
        given,
        middle,
        family,
        patronymic,
        order,
    }
}

fn is_name_prefix(word: &str) -> bool {
    NAME_PREFIXES.contains(&romanize(word).as_str())
}

/// Keeps only a-z, 0-9 and separators, never two separators in a row or one at either end.
fn clean(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        let separator = matches!(c, '.' | '_' | '-');
        if separator && out.ends_with(['.', '_', '-']) {
            continue;
        }
        out.push(c);
    }
    out.trim_matches(['.', '_', '-']).to_string()
}

fn cut(value: &str, length: usize) -> String {
    value[..length.min(value.len())]
        .trim_matches(['.', '_', '-'])
        .to_string()
}

/// SplitMix64: enough for picking numbers, with no dependency.
struct Random(u64);

impl Random {
    fn new(seed: Option<u64>) -> Self {
        Self(seed.unwrap_or_else(|| {
            use std::hash::{BuildHasher, Hasher};
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos()),
            );
            hasher.finish()
        }))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn between(&mut self, min: u64, max: u64) -> u64 {
        min + self.next() % (max - min + 1)
    }
}
