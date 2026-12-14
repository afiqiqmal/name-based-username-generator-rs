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

This is the Rust version of the PHP package [afiqiqmal/name-based-username-generator](https://github.com/afiqiqmal/name-based-username-generator). It gives the same usernames: its tests compare it with the PHP package on 8,040 names.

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
use name_based_username_generator::{NameOrder, Separator, UsernameGenerator};

let generator = UsernameGenerator::new()
    .separator(Separator::Underscore)  // None (default), Dot, Underscore, Hyphen
    .length(6, 15)                     // default 3 to 20; short names get digits added
    .max_attempts(200)                 // default 100
    .reserved(["admin", "root"])       // replaces the default list
    .fallback("member")                // for names with no letters: member1, member2…
    .skip_name_prefixes(true)          // Mohd, Muhammad, Wan, Nik, Syed, Tengku… are left out
    .order(NameOrder::Auto)            // or GivenFirst, FamilyFirst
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
- **Thai** is spelled letter by letter in a slightly different way.
- **Indic scripts other than Hindi** can be spelled slightly differently, for example Punjabi ਸਿੱਧੂ is `siddhu` here and `sidhu` in PHP.

## Limitations

- **Japanese kanji** are read as Chinese (山田 is `shantian`). Write Japanese names in kana or Latin letters.
- **Arabic, Urdu and Hebrew** leave out most vowels. About 150 common names have their usual spelling; others are spelled letter by letter.
- **Spanish double surnames** (`García Márquez`): the last word is taken as the family name. Pass [the parts separately](#separate-name-fields) to keep both. The same goes for a Hungarian name written family name first (`Nagy János`).

## Testing

```bash
cargo test
```

`tests/fixtures/parity.json` is exported from the PHP package: 8,040 names from 77 cultures and scripts with the PHP package's parsing and usernames. After changing the PHP package, export it again:

```bash
php scripts/export-parity.php ../name-based-username-generator scripts/edge-names.json > tests/fixtures/parity.json
```

## License

MIT. See [LICENSE](LICENSE).
