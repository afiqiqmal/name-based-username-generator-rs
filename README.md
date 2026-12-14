# Name-Based Username Generator (Rust)

[![tests](https://github.com/afiqiqmal/name-based-username-generator-rs/actions/workflows/tests.yml/badge.svg)](https://github.com/afiqiqmal/name-based-username-generator-rs/actions/workflows/tests.yml)
[![crates.io](https://img.shields.io/crates/v/name-based-username-generator.svg)](https://crates.io/crates/name-based-username-generator)
[![docs.rs](https://img.shields.io/docsrs/name-based-username-generator)](https://docs.rs/name-based-username-generator)
[![License](https://img.shields.io/crates/l/name-based-username-generator.svg)](LICENSE)

Generate usernames from people's real names in any culture and script.

```rust
use name_based_username_generator::{Separator, UsernameGenerator};

let generator = UsernameGenerator::new().separator(Separator::Dot);

generator.generate("Ahmad Hakim bin Ismail")?; // ahmad.hakim
generator.generate("Tan Wei Ming")?;           // weiming.tan
generator.generate("김민준")?;                  // minjun.kim
generator.generate("José María García")?;      // jose.garcia
```

This is the Rust version of the PHP package [afiqiqmal/name-based-username-generator](https://github.com/afiqiqmal/name-based-username-generator). It gives the same usernames: its tests compare it with the PHP package on 8,285 names.

It is pure Rust: no ICU or other system library, so it also runs where the PHP package's `intl` extension isn't available. Generating one username takes about 10 µs.

## Installation

```bash
cargo add name-based-username-generator
```

Requires Rust 1.88 or later.

## What it understands

| Input | Username | Why |
|---|---|---|
| `Dr. Martin Luther King Jr.` | `martinking` | Titles and suffixes are removed |
| `Tan Sri Dato' Haji Muhammad Ali bin Abu Bakar` | `muhammadali` | Malay honorifics; own given names before the father's name |
| `Ravi a/l Muthu` | `ravimuthu` | Malaysian Indian `a/l`, `a/p`, `s/o`, `d/o`; Iban `anak` |
| `Lee Kuan Yew` | `kuanyewlee` | Chinese, Korean and Vietnamese written in Latin letters, family name first |
| `Jason Tan Wei Ming` | `jasontan` | English name in front of a Chinese name |
| `Ludwig van Beethoven` | `ludwigvanbeethoven` | Particles stay with the family name (`van`, `de la`, `dos`, `von`, `al`…) |
| `Smith, John` | `johnsmith` | "Family, Given" is reordered |
| `Robert "Bob" Smith` | `robertsmith` | Nicknames in quotes or brackets are dropped |
| `Siobhán O'Brien` | `siobhanobrien` | Accents and apostrophes |
| `欧阳娜娜` | `nanaouyang` | Chinese surname split, including compound surnames |
| `김민준` | `minjunkim` | Korean surname split, customary spelling (Kim, Lee, Park) |
| `やまだ たろう` | `taroyamada` | Japanese, family name first, long vowels shortened |
| `山田太郎` | `taroyamada` | Common Japanese surnames and given names in kanji |
| `สมชาย ใจดี` | `somchaichaidi` | Thai in the official RTGS spelling |
| `Nguyễn Văn An` | `annguyen` | Vietnamese detected as family name first |
| `阿诺德·施瓦辛格` | `anuodeshiwaxinge` | Foreign names written with `·` stay given name first |
| `Анна Иванова` | `annaivanova` | Cyrillic (Russian, Ukrainian, Serbian…), Greek, Armenian, Georgian |
| `कृष्ण चंद्र` | `krishnachandra` | Indic scripts with name-friendly spelling |
| `דוד כהן` | `davidcohen` | Common Arabic, Persian and Hebrew names |

## Handling collisions

Tell the generator which usernames already exist. It moves on to the next candidate: the other patterns first, then the best one with `1`–`9`, then with random numbers.

```rust
let generator = UsernameGenerator::new()
    .separator(Separator::Dot)
    .taken(|username| db.username_exists(username));

generator.generate("Ahmad Hakim bin Ismail")?;
```

To check up to ten candidates in one query, use `taken_in`, which returns the ones already used:

```rust
let generator = UsernameGenerator::new().taken_in(|candidates: &[String]| {
    db.existing_usernames(candidates) // any iterator of strings
});
```

`suggest` returns several free usernames, for example to offer on a sign-up form:

```rust
generator.suggest("Ahmad Hakim bin Ismail", 5);
```

After `max_attempts` candidates (default 100), `generate` returns `Err(UsernameUnavailable)`.

Checking and saving are separate steps, so two sign-ups at the same moment can get the same username. Put a unique index on the column and generate again if the insert fails.

## Options

```rust
use name_based_username_generator::{ChineseDialect, NameOrder, Separator, UsernameGenerator};

let generator = UsernameGenerator::new()
    .separator(Separator::Underscore)  // None (default), Dot, Underscore, Hyphen
    .length(6, 15)                     // default 3 to 20; short names get digits added
    .max_attempts(200)                 // default 100
    .reserved(["admin", "root"])       // replaces the default list
    .fallback("member")                // for names with no letters: member1, member2…
    .skip_name_prefixes(true)          // Mohd, Muhammad, Wan, Nik, Syed, Tengku… are left out
    .order(NameOrder::Auto)            // or GivenFirst, FamilyFirst
    .chinese_dialect(ChineseDialect::Hokkien)  // Mandarin (default), Hokkien, Cantonese
    .blocked_words(["badword"])        // replaces the default offensive-word list; empty turns it off
    .seed(42);                         // repeatable random numbers, for tests
```

Configuration methods take and return the generator, so a configured generator can be cloned and shared between threads.

Invalid settings (minimum length 0, maximum below minimum, an unknown placeholder) panic when set, not when generating.

### Patterns

```rust
let generator = UsernameGenerator::new()
    .separator(Separator::Dot)
    .patterns(["{first}{sep}{last}", "{last}{sep}{f}"])
    .patronymic_patterns(["{first}{sep}{middle}"]);
```

Placeholders: `{first}` `{last}` `{middle}` (all middle names) `{f}` `{l}` `{m}` (initials) `{initials}` `{sep}`. A pattern is skipped when a placeholder it uses is empty for the name.

`patterns` also replaces the list for names with bin, binti, a/l, s/o…, where `{last}` is the father's name. Call `patronymic_patterns` after it to set that list separately.

### Chinese surnames in Hokkien or Cantonese

Malaysian and Singaporean Chinese usually spell their surname the Hokkien or Cantonese way, not in Mandarin pinyin. Names in Chinese characters can follow that:

| Name | Mandarin (default) | `ChineseDialect::Hokkien` | `ChineseDialect::Cantonese` |
|---|---|---|---|
| 陈小明 | `xiaomingchen` | `xiaomingtan` | `xiaomingchan` |
| 林志玲 | `zhilinglin` | `zhilinglim` | `zhilinglam` |
| 黄伟 | `weihuang` | `weing` | `weiwong` |
| 張學友 | `xueyouzhang` | `xueyouteo` | `xueyoucheong` |

About 80 common surnames are covered, in simplified and traditional characters. The given name stays in pinyin, and names already written in Latin letters (`Tan Wei Ming`) are not changed. Families differ, so when people type their name in Latin letters too, that spelling is the one to use.

### Offensive words

Usernames that start or end with an offensive word, in English, Malay, Indonesian, Hokkien, Cantonese or Tamil, are skipped. Each part between separators and digits is checked, and the letters together (`a.nal`):

- `Ana Lopez` gives `alopez`, not `analopez`; with a dot, `ana.lopez` is fine.
- Words inside a name are not touched: `susan.allen`, `katarzyna.zielinski`.
- Words in the person's own name are allowed: `Dick Smith` keeps `dicksmith`.

`check()` reports them too (`Choose a username without offensive words.`), reading digits as letters (`sh1t`). A list can't catch every spelling (`xfuckx` gets through), so keep a way for users to report a username. `UsernameGenerator::DEFAULT_BLOCKED_WORDS` has the list; `blocked_words()` replaces it.

## Many names at once

For an import, `generate_many()` gives every name its own username, different from the others in the batch and from those taken, in the order given:

```rust
let usernames = generator.separator(Separator::Dot).generate_many(["Ahmad Hakim", "Ahmad Hakim", "Siti Aminah"])?;
// ["ahmad.hakim", "a.hakim", "siti.aminah"]
```

Usernames given earlier in the batch are known without asking `taken` or `taken_in` again, so save the rows after the whole batch is generated.

## Separate name fields

When your form asks for the given name and the family name separately, pass both. Which part is the family name is then not guessed:

```rust
use name_based_username_generator::{Name, UsernameGenerator};

let generator = UsernameGenerator::new();

generator.generate(Name::parts("Ahmad Hakim", "Ismail"))?;      // ahmadismail
generator.generate(Name::parts("Ahmad Hakim", "bin Ismail"))?;  // ahmadhakim
generator.generate(Name::parts("Wei Ming", "Tan"))?;            // weimingtan
generator.generate(Name::parts("László", "Nagy"))?;             // laszlonagy
generator.generate(Name::parts("Lee", "Kim"))?;                 // leekim
generator.generate(Name::parts("Dr. John", "Smith, PhD"))?;     // johnsmith

// Either part may be empty.
generator.generate(Name::parts(&form.first_name, form.last_name.as_deref().unwrap_or("")))?;
```

`suggest()` and `parse()` take the same `Name`; a `&str` or `&String` is a full name. Titles and degrees are still removed, a family name starting with `bin`, `binti` or `a/l` is a father's name, and a Chinese, Korean, Japanese or Vietnamese given name keeps all its syllables.

## Checking a username someone typed

When people may choose their own username, `check()` applies the same rules as generated ones and suggests free ones when theirs can't be used:

```rust
let check = generator.check("Ahmad.Hakim", Some("Ahmad Hakim".into()), 5);

check.username;     // "ahmad.hakim": trimmed and lowercase, as it would be saved
check.available;    // false
check.problems;     // ["\"ahmad.hakim\" is already taken."]
check.suggestions;  // ["ahmad.hakim1", "ahmad.hakim2", "ahmad.hakim3", "ahmad.hakim4", "ahmad.hakim5"]
```

| Typed | Problem |
|---|---|
| `ahmad hakim` | Use only letters a-z, digits, ".", "_" and "-"; remove spaces. |
| `ab` | Use at least 3 characters; this has 2. |
| `ahmad.hakim.the.great.one` | Use at most 20 characters; this has 25. |
| `.ahmad..` | Start and end with a letter or digit. Don't put ".", "_" or "-" next to each other. |
| `admin` | "admin" is reserved. |

Every problem is listed, so a form can show them all at once. Suggestions start with the typed username cleaned up (`ahmad hakim` → `ahmadhakim`) and with numbers added, then come from the name when you pass one. The length, reserved words and `taken` callbacks are the generator's. Letters, digits, `.`, `_` and `-` are allowed whatever the separator.

## Email addresses

```rust
let generator = UsernameGenerator::new().separator(Separator::Dot);

generator.email("Ahmad Hakim bin Ismail", "example.com")?;  // "ahmad.hakim@example.com"
generator.suggest_emails("Tan Wei Ming", "example.com", 3);
// ["weiming.tan@example.com", "w.tan@example.com", "weiming.t@example.com"]
```

The `taken` and `taken_in` callbacks receive whole addresses, so they can query the email column directly. A domain that doesn't look like `example.com` panics.

## Display names and initials

The name a person goes by, for a profile or a greeting, and initials for an avatar:

| Name | `display_name()` | `initials(name, 2)` |
|---|---|---|
| Muhammad Amirul Hakim bin Zulkifli | Amirul Hakim | AH |
| DR. JOHN QUINCY SMITH | John Smith | JS |
| ludwig van beethoven | Ludwig van Beethoven | LV |
| Tan Wei Ming | Tan Wei Ming | TW |
| 山田 太郎 | 山田太郎 | YT |
| 김민준 | 김민준 | KM |
| Иванов Иван Иванович | Иван Иванов | II |

Titles, middle names, the father's name and prefixes such as Muhammad and Mohd are left out (a name that is only a prefix and one more word, like Muhammad Ali, is kept whole). The name stays in its own script, family name first where it is written that way. Words in all capitals or all lowercase are capitalized; mixed case such as `McDonald` is kept. `initials(name, 3)` gives up to three letters (`JQS`).

## From an email address

```rust
let name = UsernameGenerator::name_from_email("john.smith+news@example.com"); // "John Smith"
```

## Parsing only

```rust
use name_based_username_generator::{romanize, NameOrder, NameParser};

let parsed = NameParser::new().parse("Muhammad Amirul Hakim bin Zulkifli", NameOrder::Auto);
// given "Muhammad", middle ["Amirul", "Hakim"], family Some("Zulkifli"), patronymic true

romanize("Дмитрий"); // "dmitry"
```

## Differences from the PHP package

The PHP package uses ICU for scripts it has no rules of its own for. This crate uses its own rules and [any_ascii](https://crates.io/crates/any_ascii):

- **Khmer, Lao, Sinhala, Tibetan and other scripts** give a username instead of the fallback `user1`.
- **Indic scripts other than Hindi** can be spelled slightly differently, for example Punjabi ਸਿੱਧੂ is `siddhu` here and `sidhu` in PHP.

## Limitations

- **Japanese kanji**: about 200 common surnames and 180 given names have their Japanese reading (`山田太郎` → `taroyamada`). Other kanji are read with Chinese pronunciations (`西園寺` → `xiyuansi`), and a given name is read as Japanese only after one of those surnames. Kana are always correct.
- **Thai** follows the official RTGS spelling (`ใจดี` → `chaidi`), which can differ from the spelling a family uses in English (`Jaidee`). Thai doesn't write every vowel, so they are inferred; a few names come out differently from a dictionary (`ธนพล` → `thonphon`, not `thanaphon`).
- **Arabic, Urdu and Hebrew** leave out most vowels. About 150 common names have their usual spelling; others are spelled letter by letter.
- **Spanish double surnames** (`García Márquez`): the last word is taken as the family name. Pass [the parts separately](#separate-name-fields) to keep both. The same goes for a Hungarian name written family name first (`Nagy János`).

## Testing

```bash
cargo test
```

`tests/fixtures/parity.json` is exported from the PHP package: 8,285 names from 79 cultures and scripts with the PHP package's parsing, usernames (also in Hokkien and Cantonese), display names, initials and checks. After changing the PHP package, export it again:

```bash
php scripts/export-parity.php ../name-based-username-generator scripts/edge-names.json > tests/fixtures/parity.json
```

## License

MIT. See [LICENSE](LICENSE).
