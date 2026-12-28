//! Generates usernames from a person's real name.

use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use unicode_normalization::char::is_combining_mark;

use crate::data::{
    DEFAULT_BLOCKED_WORDS, DEFAULT_PATRONYMIC_PATTERNS, DEFAULT_PATTERNS, DEFAULT_RESERVED,
    LOWERCASE_PARTICLES, NAME_PREFIXES,
};
use crate::parser::{NameOrder, NameParser, ParsedName};
use crate::romanizer::{ChineseDialect, romanize, romanize_family_in, romanize_given};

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

/// The result of [`UsernameGenerator::check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsernameCheck {
    /// The username trimmed and lowercase, as it would be saved.
    pub username: String,
    /// Whether it follows every rule and is not taken.
    pub available: bool,
    /// What is wrong with it, each as a sentence to show the person.
    pub problems: Vec<String>,
    /// Available usernames like it, then from the name, when it can't be used.
    pub suggestions: Vec<String>,
}

static HAN_OR_HANGUL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{Han}\p{Hangul}]+$").unwrap());
static CYRILLIC_LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Cyrillic}").unwrap());
static EMAIL_DOMAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z](?:[a-z0-9-]{0,61}[a-z0-9])?$")
        .unwrap()
});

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
    chinese_dialect: ChineseDialect,
    blocked_words: Vec<String>,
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
            .field("chinese_dialect", &self.chinese_dialect)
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
    /// Words a username must not start or end with, in English, Malay, Indonesian, Hokkien,
    /// Cantonese and Tamil. Each part between separators and digits is checked ("fuckyou",
    /// "john.dick", "a.nal" are caught; "susan.allen" and "katarzyna.zielinski" are not), except
    /// words that are in the person's own name: Dick Smith and Hancock keep their names.
    pub const DEFAULT_BLOCKED_WORDS: &'static [&'static str] = DEFAULT_BLOCKED_WORDS;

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
            chinese_dialect: ChineseDialect::Mandarin,
            blocked_words: owned(DEFAULT_BLOCKED_WORDS),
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

    /// How Chinese surnames in Chinese characters are spelled: 陈 is "chen" in Mandarin (the
    /// default), "tan" in Hokkien and "chan" in Cantonese. Given names stay in pinyin.
    pub fn chinese_dialect(mut self, dialect: ChineseDialect) -> Self {
        self.chinese_dialect = dialect;
        self
    }

    /// Words usernames must not contain. Replaces
    /// [`DEFAULT_BLOCKED_WORDS`](Self::DEFAULT_BLOCKED_WORDS); an empty list turns the check
    /// off. Only letters a-z count.
    pub fn blocked_words<S: AsRef<str>>(mut self, words: impl IntoIterator<Item = S>) -> Self {
        self.blocked_words = Vec::new();
        for word in words {
            let word: String = word
                .as_ref()
                .to_ascii_lowercase()
                .chars()
                .filter(char::is_ascii_lowercase)
                .collect();
            if !word.is_empty() && !self.blocked_words.contains(&word) {
                self.blocked_words.push(word);
            }
        }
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
        self.available(self.candidates(name.into()), count)
    }

    /// Usernames for many names at once, such as the rows of an import, each different from the
    /// others and from those taken, in the order given.
    ///
    /// ```
    /// use name_based_username_generator::{Separator, UsernameGenerator};
    ///
    /// let generator = UsernameGenerator::new().separator(Separator::Dot);
    /// let usernames = generator.generate_many(["Ahmad Hakim", "Ahmad Hakim", "Siti Aminah"]).unwrap();
    ///
    /// assert_eq!(usernames, ["ahmad.hakim", "a.hakim", "siti.aminah"]);
    /// ```
    pub fn generate_many<'a, N: Into<Name<'a>>>(
        &self,
        names: impl IntoIterator<Item = N>,
    ) -> Result<Vec<String>, UsernameUnavailable> {
        let used: Arc<Mutex<HashSet<String>>> = Arc::default();
        let mut generator = self.clone();

        if let Some(taken_in) = self.taken_in.clone() {
            let used = used.clone();
            generator.taken_in = Some(Arc::new(move |candidates: &[String]| {
                let used = used.lock().unwrap_or_else(|e| e.into_inner());
                let (mut in_batch, rest): (HashSet<String>, Vec<String>) = (
                    candidates
                        .iter()
                        .filter(|c| used.contains(*c))
                        .cloned()
                        .collect(),
                    candidates
                        .iter()
                        .filter(|c| !used.contains(*c))
                        .cloned()
                        .collect(),
                );
                drop(used);
                if !rest.is_empty() {
                    in_batch.extend(taken_in(&rest));
                }
                in_batch
            }));
        } else {
            let taken = self.taken.clone();
            let used = used.clone();
            generator.taken = Some(Arc::new(move |candidate: &str| {
                used.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(candidate)
                    || taken.as_ref().is_some_and(|taken| taken(candidate))
            }));
        }

        names
            .into_iter()
            .map(|name| {
                let username = generator.generate(name)?;
                used.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(username.clone());
                Ok(username)
            })
            .collect()
    }

    /// The name as the person goes by it, for a profile or a greeting: "Muhammad Amirul Hakim bin
    /// Zulkifli" is "Amirul Hakim", "DR. JOHN QUINCY SMITH" "John Smith", "山田 太郎" "山田太郎".
    ///
    /// ```
    /// use name_based_username_generator::UsernameGenerator;
    ///
    /// let generator = UsernameGenerator::new();
    ///
    /// assert_eq!(generator.display_name("ludwig van beethoven"), "Ludwig van Beethoven");
    /// assert_eq!(generator.display_name("Иванов Иван Иванович"), "Иван Иванов");
    /// ```
    pub fn display_name<'a>(&self, name: impl Into<Name<'a>>) -> String {
        let parsed = without_prefixes(self.parse(name));
        let parts = display_parts(&parsed, false);
        let joined: String = parts.iter().map(|(text, _)| text.as_str()).collect();
        let compact = parts.len() == 2 && HAN_OR_HANGUL.is_match(&joined);

        let mut words: Vec<String> = Vec::new();
        for (text, _) in &parts {
            for word in text.split(' ') {
                let first = words.is_empty();
                words.push(capitalize(word, first));
            }
        }

        words.join(if compact { "" } else { " " })
    }

    /// Initials in Latin capitals, for an avatar: "Amirul Hakim bin Zulkifli" is "AH", "John
    /// Quincy Smith" "JS" ("JQS" with a length of 3), "Tan Wei Ming" "TW", "김민준" "KM".
    ///
    /// # Panics
    ///
    /// When `length` is 0.
    pub fn initials<'a>(&self, name: impl Into<Name<'a>>, length: usize) -> String {
        assert!(
            length >= 1,
            "Initials length must be at least 1; got {length}."
        );

        let parsed = without_prefixes(self.parse(name));
        let own_names = parsed.patronymic || parsed.family.is_none();
        let parts = if parsed.given.is_empty() {
            Vec::new()
        } else if own_names {
            std::iter::once((parsed.given.clone(), Role::Given))
                .chain(parsed.middle.iter().map(|m| (m.clone(), Role::Middle)))
                .collect()
        } else {
            display_parts(&parsed, true)
        };

        let mut letters: Vec<char> = parts
            .iter()
            .filter_map(|(text, role)| {
                let latin = match role {
                    Role::Family => romanize_family_in(text, self.chinese_dialect),
                    Role::Given => romanize_given(text, parsed.family.as_deref()),
                    Role::Middle => romanize(text),
                };
                latin.chars().next().map(|c| c.to_ascii_uppercase())
            })
            .collect();

        if letters.len() > length {
            // Own given names in order; otherwise the first and the last part, as in "JS".
            if own_names || length == 1 {
                letters.truncate(length);
            } else {
                let last = letters[letters.len() - 1];
                letters.truncate(length - 1);
                letters.push(last);
            }
        }

        letters.into_iter().collect()
    }

    /// An available email address for the name at the domain, such as "ahmad.hakim@example.com".
    /// The [`taken`](Self::taken) and [`taken_in`](Self::taken_in) callbacks are given whole addresses.
    ///
    /// # Panics
    ///
    /// When the domain does not look like "example.com".
    pub fn email<'a>(
        &self,
        name: impl Into<Name<'a>>,
        domain: &str,
    ) -> Result<String, UsernameUnavailable> {
        let domain = email_domain(domain);
        let local = self.for_email(&domain).generate(name)?;
        Ok(format!("{local}@{domain}"))
    }

    /// Up to `count` available email addresses for the name at the domain, best first.
    ///
    /// # Panics
    ///
    /// When the domain does not look like "example.com".
    pub fn suggest_emails<'a>(
        &self,
        name: impl Into<Name<'a>>,
        domain: &str,
        count: usize,
    ) -> Vec<String> {
        let domain = email_domain(domain);
        self.for_email(&domain)
            .suggest(name, count)
            .into_iter()
            .map(|local| format!("{local}@{domain}"))
            .collect()
    }

    /// Checks a username someone typed against the rules generated usernames follow: the
    /// length, reserved words, letters a-z, digits and ".", "_", "-" (not at either end, not two
    /// together), and the taken callbacks. When it can't be used, suggests up to `suggestions`
    /// available ones like it, then ones from the name.
    ///
    /// ```
    /// use name_based_username_generator::{Separator, UsernameGenerator};
    ///
    /// let generator = UsernameGenerator::new()
    ///     .separator(Separator::Dot)
    ///     .taken(|username| username == "ahmad.hakim");
    /// let check = generator.check("Ahmad.Hakim", Some("Ahmad Hakim".into()), 3);
    ///
    /// assert!(!check.available);
    /// assert_eq!(check.problems, ["\"ahmad.hakim\" is already taken."]);
    /// assert_eq!(check.suggestions, ["ahmad.hakim1", "ahmad.hakim2", "ahmad.hakim3"]);
    /// ```
    pub fn check(
        &self,
        username: &str,
        name: Option<Name<'_>>,
        suggestions: usize,
    ) -> UsernameCheck {
        let username = username.trim().to_lowercase();
        let allowed = name
            .map(|name| self.allowed_words(&self.values(&self.parse(name))))
            .unwrap_or_default();
        let mut problems = self.problems(&username, &allowed);
        let available = problems.is_empty()
            && !self
                .available(self.listed([username.clone()]), 1)
                .is_empty();

        if problems.is_empty() && !available {
            problems.push(format!("\"{username}\" is already taken."));
        }

        let suggestions = if available {
            Vec::new()
        } else {
            self.available(self.similar(&username, name, &allowed), suggestions)
        };

        UsernameCheck {
            username,
            available,
            problems,
            suggestions,
        }
    }

    /// Up to `count` available candidates from the list, making random ones only when the
    /// earlier ones are all taken.
    fn available(&self, mut list: Candidates, count: usize) -> Vec<String> {
        let mut suggestions = Vec::new();
        if count == 0 {
            return suggestions;
        }

        let size = if self.taken_in.is_some() {
            BATCH_SIZE
        } else {
            1
        };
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
                    || (list.typed
                        && self.offensive(candidate, &list.allowed(), true)
                        && !self.offensive(candidate, &list.allowed(), false))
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
        let allowed = self.allowed_words(&values);
        let mut list = self.empty_candidates();
        let mut base: Option<String> = None;

        let patterns = if parsed.patronymic {
            &self.patronymic_patterns
        } else {
            &self.patterns
        };
        for pattern in patterns {
            let Some(candidate) = self
                .render(pattern, &values)
                .filter(|c| !self.offensive(c, &allowed, false))
            else {
                continue;
            };
            base.get_or_insert_with(|| candidate.clone());
            if self.acceptable(&candidate) {
                list.push(candidate);
            }
        }

        // A long name whose every pattern is too long: the best one, shortened.
        list.allowed = allowed.iter().map(|w| w.to_string()).collect();
        if let Some(best) = base.as_mut().filter(|_| list.items.is_empty()) {
            let short = self.inoffensive_cut(best, self.max_length, &allowed);
            if self.acceptable(&short) {
                list.push(short);
            }
            *best = cut(best, self.max_length);
        }

        let base = base.unwrap_or_else(|| self.fallback.clone());
        self.add_numbered(&mut list, base, true);
        list
    }

    fn empty_candidates(&self) -> Candidates {
        Candidates {
            items: Vec::new(),
            allowed: Vec::new(),
            typed: false,
            seen: HashSet::new(),
            limit: self.max_attempts,
            base: String::new(),
            random: Random::new(self.seed),
            attempt: 0,
            shortfall: 0,
        }
    }

    /// The given candidates only, with no random ones.
    fn listed(&self, candidates: impl IntoIterator<Item = String>) -> Candidates {
        let mut list = self.empty_candidates();
        list.attempt = self.max_attempts;
        for candidate in candidates {
            list.push(candidate);
        }
        list
    }

    /// The base with 1 to 9 added, and random numbers after them.
    /// `checked` is false for a typed username, numbered without the blocked-word check.
    fn add_numbered(&self, list: &mut Candidates, base: String, checked: bool) {
        for n in 1..=9 {
            let number = n.to_string();
            let candidate = if checked {
                self.numbered(&base, &number, &list.allowed)
            } else {
                cut(&base, self.max_length.saturating_sub(number.len())) + &number
            };
            if self.acceptable(&candidate) {
                list.push(candidate);
            }
        }

        list.shortfall = self.min_length.saturating_sub(base.len());
        list.base = base;
    }

    /// Usernames like the one typed: itself cleaned up, then with 1 to 9; then from the name;
    /// then the typed one with random numbers when there is no name.
    fn similar(&self, username: &str, name: Option<Name>, allowed: &[&str]) -> Candidates {
        let mut list = self.empty_candidates();
        list.allowed = allowed.iter().map(|w| w.to_string()).collect();
        list.seen.insert(username.to_string());

        let mut ascii = String::new();
        let mut other = String::new();
        for c in username.chars().chain(std::iter::once(' ')) {
            if c.is_ascii() {
                ascii.push_str(&romanize(&std::mem::take(&mut other)));
                ascii.push(c);
            } else {
                other.push(c);
            }
        }
        let mut base = cut(&clean(&ascii), self.max_length);
        if self.offensive(&base, allowed, true) {
            base.clear();
        }

        if !base.is_empty() && self.acceptable(&base) {
            list.push(base.clone());
        }
        if base.is_empty() {
            list.attempt = self.max_attempts;
        } else {
            self.add_numbered(&mut list, base, false);
        }

        if let Some(name) = name {
            let from_name = self.candidates(name);
            for candidate in from_name.items {
                list.push(candidate);
            }
            list.base = from_name.base;
            list.shortfall = from_name.shortfall;
            list.attempt = 0;
        }

        // A number that check() reads as a letter can spell a word: "naz1" is "nazi".
        list.typed = true;
        list
    }

    fn problems(&self, username: &str, allowed: &[&str]) -> Vec<String> {
        let mut problems = Vec::new();

        let mut characters: Vec<String> = Vec::new();
        for c in username.chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
                continue;
            }
            let shown = if c == ' ' {
                "spaces".to_string()
            } else {
                format!("\"{c}\"")
            };
            if !characters.contains(&shown) {
                characters.push(shown);
            }
        }
        if !characters.is_empty() {
            problems.push(format!(
                "Use only letters a-z, digits, \".\", \"_\" and \"-\"; remove {}.",
                characters.join(", ")
            ));
        }

        let length = username.chars().count();
        if length < self.min_length {
            problems.push(format!(
                "Use at least {} characters; this has {length}.",
                self.min_length
            ));
        } else if length > self.max_length {
            problems.push(format!(
                "Use at most {} characters; this has {length}.",
                self.max_length
            ));
        }

        let separator = |c: char| matches!(c, '.' | '_' | '-');
        if username.starts_with(separator) || username.ends_with(separator) {
            problems.push("Start and end with a letter or digit.".to_string());
        }
        let chars: Vec<char> = username.chars().collect();
        if chars.windows(2).any(|w| separator(w[0]) && separator(w[1])) {
            problems.push("Don't put \".\", \"_\" or \"-\" next to each other.".to_string());
        }

        if self.reserved.iter().any(|r| r == username) {
            problems.push(format!("\"{username}\" is reserved."));
        }

        if self.offensive(username, allowed, true) {
            problems.push("Choose a username without offensive words.".to_string());
        }

        problems
    }

    /// The blocked words in the person's own name, which their usernames may contain.
    fn allowed_words(&self, values: &Values) -> Vec<&str> {
        let parts: Vec<String> = [values.first.as_str(), values.last.as_str()]
            .into_iter()
            .chain(values.middles.iter().map(String::as_str))
            .map(|part| part.chars().filter(char::is_ascii_lowercase).collect())
            .collect();

        self.blocked_words
            .iter()
            .filter(|word| parts.iter().any(|part| part.contains(word.as_str())))
            .map(String::as_str)
            .collect()
    }

    /// Whether a part of the username between separators and digits starts or ends with a
    /// blocked word, or its letters together are one ("a.nal"). A typed username is also read
    /// with digits as letters ("sh1t").
    fn offensive(&self, username: &str, allowed: &[&str], typed: bool) -> bool {
        let read: String = username
            .chars()
            .map(|c| match c {
                '0' if typed => 'o',
                '1' if typed => 'i',
                '3' if typed => 'e',
                '4' | '@' if typed => 'a',
                '5' | '$' if typed => 's',
                '7' if typed => 't',
                _ => c,
            })
            .collect();
        let parts: Vec<&str> = read
            .split(|c: char| !c.is_ascii_lowercase())
            .filter(|part| !part.is_empty())
            .collect();
        let letters = parts.concat();

        self.blocked_words
            .iter()
            .filter(|word| !allowed.contains(&word.as_str()))
            .any(|word| {
                letters == *word
                    || parts.iter().any(|part| {
                        part.starts_with(word.as_str()) || part.ends_with(word.as_str())
                    })
            })
    }

    /// The generator with the taken callbacks given whole addresses at the domain.
    fn for_email(&self, domain: &str) -> Self {
        let mut clone = self.clone();
        let suffix = format!("@{domain}");

        if let Some(taken) = self.taken.clone() {
            let suffix = suffix.clone();
            clone.taken = Some(Arc::new(move |local: &str| {
                taken(&format!("{local}{suffix}"))
            }));
        }
        if let Some(taken_in) = self.taken_in.clone() {
            clone.taken_in = Some(Arc::new(move |locals: &[String]| {
                let addresses: Vec<String> = locals
                    .iter()
                    .map(|local| format!("{local}{suffix}"))
                    .collect();
                taken_in(&addresses)
                    .into_iter()
                    .map(|address| match address.strip_suffix(suffix.as_str()) {
                        Some(local) => local.to_string(),
                        None => address,
                    })
                    .collect()
            }));
        }

        clone
    }

    /// Adds the next random-number candidate. False when the attempts are used up.
    /// The numbers get one digit longer every ten tries, and long enough to reach the minimum length.
    fn add_random(&self, list: &mut Candidates) -> bool {
        while !list.full() && list.attempt < self.max_attempts {
            let digits = (2 + list.attempt / 10).min(9).max(list.shortfall);
            let head = digits.min(9) as u32;
            list.attempt += 1;
            let mut number = list
                .random
                .between(10u64.pow(head - 1), 10u64.pow(head) - 1)
                .to_string();
            // A minimum length more than 9 digits past the name.
            while number.len() < digits {
                number += &list.random.between(0, 9).to_string();
            }
            let candidate = self.numbered(&list.base, &number, &list.allowed);
            if self.acceptable(&candidate) && list.push(candidate) {
                return true;
            }
        }
        false
    }

    fn values(&self, parsed: &ParsedName) -> Values {
        let first = romanize_given(&parsed.given, parsed.family.as_deref());
        let last = parsed
            .family
            .as_deref()
            .map(|family| romanize_family_in(family, self.chinese_dialect))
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
            middles,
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

    fn numbered(&self, base: &str, number: &str, allowed: &[String]) -> String {
        let allowed: Vec<&str> = allowed.iter().map(String::as_str).collect();
        let length = self.max_length.saturating_sub(number.len());
        self.inoffensive_cut(base, length, &allowed) + number
    }

    /// The value cut to the length, and further while cutting leaves a blocked word at an end.
    fn inoffensive_cut(&self, value: &str, length: usize, allowed: &[&str]) -> String {
        let mut short = cut(value, length);
        while !short.is_empty() && short != value && self.offensive(&short, allowed, false) {
            short = cut(&short, short.len() - 1);
        }
        short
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
    middles: Vec<String>,
    f: String,
    l: String,
    m: String,
    initials: String,
}

struct Candidates {
    items: Vec<String>,
    /// Blocked words in the person's own name.
    allowed: Vec<String>,
    /// Whether to leave out what `check` would reject.
    typed: bool,
    seen: HashSet<String>,
    limit: usize,
    base: String,
    random: Random,
    attempt: usize,
    shortfall: usize,
}

impl Candidates {
    fn allowed(&self) -> Vec<&str> {
        self.allowed.iter().map(String::as_str).collect()
    }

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

#[derive(Clone, Copy)]
enum Role {
    Given,
    Middle,
    Family,
}

/// The parts of the name a person goes by, in the order they are written.
fn display_parts(parsed: &ParsedName, with_middle: bool) -> Vec<(String, Role)> {
    if parsed.given.is_empty() {
        return Vec::new();
    }

    let given = (parsed.given.clone(), Role::Given);
    let middle = parsed.middle.iter().map(|m| (m.clone(), Role::Middle));

    if parsed.patronymic {
        return std::iter::once(given).chain(middle).collect();
    }
    let Some(family) = &parsed.family else {
        return vec![given];
    };
    let family = (family.clone(), Role::Family);

    // Family name first, as in "Tan Wei Ming" and "Nguyễn Văn An"; Russian is shown given name first.
    if parsed.order == NameOrder::FamilyFirst && !CYRILLIC_LETTER.is_match(&family.0) {
        return std::iter::once(family)
            .chain(middle)
            .chain(std::iter::once(given))
            .collect();
    }
    if with_middle {
        std::iter::once(given)
            .chain(middle)
            .chain(std::iter::once(family))
            .collect()
    } else {
        vec![given, family]
    }
}

/// "AHMAD" and "ahmad" become "Ahmad", "o'brien" "O'Brien"; "van" stays lowercase after the first word.
fn capitalize(word: &str, first: bool) -> String {
    let lower = word.to_lowercase();
    let cased = word.chars().any(|c| c.is_uppercase() || c.is_lowercase());
    if !cased || (word != word.to_uppercase() && word != lower) {
        return word.to_string();
    }
    if !first && LOWERCASE_PARTICLES.contains(&lower.as_str()) {
        return lower;
    }

    let chars: Vec<char> = lower.chars().collect();
    let mut out = String::with_capacity(lower.len());
    for (i, &c) in chars.iter().enumerate() {
        let previous = i.checked_sub(1).map(|j| chars[j]);
        // A word starts after anything but a letter, digit or apostrophe: "jean-paul" is "Jean-Paul".
        // A combining mark stays in the word of the letter it is on: "i̇lkay" from "İLKAY".
        let starts_word = previous.is_none_or(|p| {
            if is_combining_mark(p) {
                !chars[..i]
                    .iter()
                    .rev()
                    .find(|&&b| !is_combining_mark(b))
                    .is_some_and(|b| b.is_lowercase() || b.is_uppercase())
            } else {
                !p.is_alphanumeric() && !matches!(p, '\'' | '’')
            }
        });
        // O'Brien, D'Angelo.
        let after_o_apostrophe = i >= 2
            && matches!(chars[i - 1], '\'' | '’')
            && matches!(chars[i - 2], 'o' | 'd')
            && (i == 2 || !chars[i - 3].is_alphanumeric());
        if starts_word || (after_o_apostrophe && c.is_lowercase()) {
            title_case(c, &mut out);
        } else {
            out.push(c);
        }
    }
    out
}

/// The title-case form, which differs from the capital for Georgian (written without capitals)
/// and the letter pairs ǆ, ǉ, ǌ and ǳ.
fn title_case(c: char, out: &mut String) {
    match c {
        '\u{10D0}'..='\u{10FF}' => out.push(c),
        'ǆ' | 'Ǆ' => out.push('ǅ'),
        'ǉ' | 'Ǉ' => out.push('ǈ'),
        'ǌ' | 'Ǌ' => out.push('ǋ'),
        'ǳ' | 'Ǳ' => out.push('ǲ'),
        // "ß" is "Ss" and "ﬁ" "Fi": only the first letter of a longer capital stays one.
        _ => {
            let mut upper = c.to_uppercase();
            out.extend(upper.next());
            out.extend(upper.flat_map(char::to_lowercase));
        }
    }
}

fn email_domain(domain: &str) -> String {
    let clean = domain.trim().trim_start_matches('@').to_ascii_lowercase();
    assert!(
        (1..=253).contains(&clean.len()) && EMAIL_DOMAIN.is_match(&clean),
        "Email domain must look like \"example.com\"; got \"{domain}\"."
    );
    clean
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
