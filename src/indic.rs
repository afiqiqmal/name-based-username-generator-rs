//! Brahmic scripts of India (Devanagari, Bengali, Gurmukhi, Gujarati, Odia, Tamil, Telugu, Kannada,
//! Malayalam), spelt the way names are usually written: शर्मा is "sharma", முருகன் is "murugan".
//!
//! These scripts share one layout (each block is 128 code points, letters at the same offsets),
//! so one table serves them all.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Devanagari,
    Bengali,
    Gurmukhi,
    Gujarati,
    Odia,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
}

const BLOCKS: [(u32, Script); 9] = [
    (0x0900, Script::Devanagari),
    (0x0980, Script::Bengali),
    (0x0A00, Script::Gurmukhi),
    (0x0A80, Script::Gujarati),
    (0x0B00, Script::Odia),
    (0x0B80, Script::Tamil),
    (0x0C00, Script::Telugu),
    (0x0C80, Script::Kannada),
    (0x0D00, Script::Malayalam),
];

const NUKTA: u32 = 0x3C;
const VIRAMA: u32 = 0x4D;

/// The script and offset in its block of a character, if it is in one of the blocks.
fn locate(c: char) -> Option<(Script, u32)> {
    let code = c as u32;
    BLOCKS
        .iter()
        .find(|(base, _)| (*base..*base + 0x80).contains(&code))
        .map(|&(base, script)| (script, code - base))
}

fn is_consonant(offset: u32) -> bool {
    (0x15..=0x39).contains(&offset) || (0x58..=0x5F).contains(&offset)
}

fn consonant(offset: u32, script: Script) -> &'static str {
    match offset {
        0x15 => "k",
        0x16 => "kh",
        0x17 => "g",
        0x18 => "gh",
        0x19 => "n",
        0x1A if script == Script::Tamil => "s",
        0x1A => "ch",
        0x1B => "chh",
        0x1C => "j",
        0x1D => "jh",
        0x1E => "n",
        0x1F => "t",
        0x20 => "th",
        0x21 => "d",
        0x22 => "dh",
        0x23 => "n",
        0x24 => "t",
        0x25 => "th",
        0x26 => "d",
        0x27 => "dh",
        0x28 | 0x29 => "n",
        0x2A => "p",
        0x2B => "ph",
        0x2C => "b",
        0x2D => "bh",
        0x2E => "m",
        0x2F => "y",
        0x30 | 0x31 => "r",
        0x32 | 0x33 => "l",
        0x34 => "zh",
        0x35 => "v",
        0x36 | 0x37 => "sh",
        0x38 => "s",
        0x39 => "h",
        // Letters with a nukta, precomposed.
        0x58 => "q",
        0x59 => "kh",
        0x5A => "g",
        0x5B => "z",
        0x5C => "r",
        0x5D => "rh",
        0x5E => "f",
        0x5F => "y",
        _ => "",
    }
}

/// A consonant followed by a nukta: क़ is "q", ज़ "z", फ़ "f".
fn with_nukta(offset: u32) -> Option<&'static str> {
    Some(match offset {
        0x15 => "q",
        0x16 => "kh",
        0x17 => "g",
        0x1C => "z",
        0x21 => "r",
        0x22 => "rh",
        0x2B => "f",
        0x2F => "y",
        _ => return None,
    })
}

/// Independent vowels (0x05–0x14, 0x60–0x61) and vowel signs (0x3E–0x4C, 0x62–0x63).
fn vowel(offset: u32) -> Option<&'static str> {
    Some(match offset {
        0x05 | 0x06 | 0x3E => "a",
        0x07 | 0x08 | 0x3F | 0x40 => "i",
        0x09 | 0x0A | 0x41 | 0x42 => "u",
        0x0B | 0x43 | 0x44 | 0x60 => "ri",
        0x0C | 0x61 | 0x62 | 0x63 => "li",
        0x0D..=0x0F | 0x45..=0x47 => "e",
        0x10 | 0x48 => "ai",
        0x11..=0x13 | 0x49..=0x4B => "o",
        0x14 | 0x4C => "au",
        _ => return None,
    })
}

/// The name in Latin letters, or `None` when the word has no letters of these scripts.
pub(crate) fn romanize(word: &str) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let located: Vec<Option<(Script, u32)>> = chars.iter().map(|&c| locate(c)).collect();
    let script = located.iter().flatten().next()?.0;

    let mut latin = String::new();
    let mut i = 0;
    while i < chars.len() {
        let Some((current, offset)) = located[i] else {
            latin.push_str(any_ascii::any_ascii_char(chars[i]));
            i += 1;
            continue;
        };
        let at = i;
        let next = |n: usize| located.get(at + n).copied().flatten().map(|(_, o)| o);

        if is_consonant(offset) {
            let mut letter = consonant(offset, current);
            let mut sign_at = 1;
            if next(1) == Some(NUKTA) {
                letter = with_nukta(offset).unwrap_or(letter);
                sign_at = 2;
                i += 1;
            }
            latin.push_str(letter);

            match next(sign_at) {
                Some(VIRAMA) => i += 1,
                Some(sign) if (0x3E..=0x4C).contains(&sign) || (0x62..=0x63).contains(&sign) => {
                    latin.push_str(vowel(sign).unwrap_or(""));
                    i += 1;
                }
                _ => latin.push('a'),
            }
        } else if let Some(v) = vowel(offset) {
            latin.push_str(v);
        } else {
            match (current, offset) {
                // Candrabindu, anusvara, Gurmukhi tippi: a nasal.
                (_, 0x01 | 0x02) | (Script::Gurmukhi, 0x70) => latin.push('n'),
                (_, 0x03) => latin.push('h'),
                (_, 0x66..=0x6F) => latin.push(char::from(b'0' + (offset - 0x66) as u8)),
                // Gurmukhi addak doubles the next consonant: ਸਿੱਧੂ is "siddhu".
                (Script::Gurmukhi, 0x71) => {
                    if let Some(o) = next(1).filter(|&o| is_consonant(o)) {
                        latin.push_str(&consonant(o, current)[..1]);
                    }
                }
                // Malayalam chillu letters: consonants without a vowel.
                (Script::Malayalam, 0x7A) => latin.push('n'),
                (Script::Malayalam, 0x7B) => latin.push('n'),
                (Script::Malayalam, 0x7C) => latin.push('r'),
                (Script::Malayalam, 0x7D | 0x7E) => latin.push('l'),
                (Script::Malayalam, 0x7F) => latin.push('k'),
                (Script::Odia, 0x71) => latin.push('w'),
                _ => {}
            }
        }
        i += 1;
    }

    let mut latin = crate::romanizer::latin_only(&latin);

    if script == Script::Tamil {
        latin = voice_between_vowels(&latin);
    } else if drops_final_schwa(script, &located) && latin.len() > 2 && latin.ends_with('a') {
        latin.pop();
    }

    Some(latin)
}

/// Hindi, Bengali, Punjabi and Gujarati do not pronounce the vowel after a final single
/// consonant: राहुल is "rahul", not "rahula". After a consonant cluster it stays: कृष्ण is "krishna".
fn drops_final_schwa(script: Script, located: &[Option<(Script, u32)>]) -> bool {
    if !matches!(
        script,
        Script::Devanagari | Script::Bengali | Script::Gurmukhi | Script::Gujarati
    ) {
        return false;
    }

    let offsets: Vec<u32> = located.iter().flatten().map(|&(_, o)| o).collect();
    let mut end = offsets.len();
    if end > 0 && offsets[end - 1] == NUKTA {
        end -= 1;
    }
    end > 0 && is_consonant(offsets[end - 1]) && (end < 2 || offsets[end - 2] != VIRAMA)
}

/// Tamil க, ட, த, ப between vowels are voiced: முருகன் is "murugan", not "murukan".
fn voice_between_vowels(latin: &str) -> String {
    let bytes = latin.as_bytes();
    let vowel = |i: Option<&u8>| matches!(i, Some(b'a' | b'e' | b'i' | b'o' | b'u'));

    bytes
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            let between = i > 0 && vowel(bytes.get(i - 1)) && vowel(bytes.get(i + 1));
            match b {
                b'k' if between => 'g',
                b't' if between => 'd',
                b'p' if between => 'b',
                other => other as char,
            }
        })
        .collect()
}
