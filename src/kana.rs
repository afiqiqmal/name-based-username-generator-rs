//! Japanese kana in Hepburn romanization: しょうへい is "shouhei", がっこう "gakkou".

use unicode_normalization::UnicodeNormalization;

/// Hiragana from あ (U+3042) to ゖ (U+3096) in code point order; small kana are listed too.
const HIRAGANA: [&str; 86] = [
    "a", "a", "i", "i", "u", "u", "e", "e", "o",
    "o", // ぁ あ ぃ い ぅ う ぇ え ぉ お
    "ka", "ga", "ki", "gi", "ku", "gu", "ke", "ge", "ko", "go", //
    "sa", "za", "shi", "ji", "su", "zu", "se", "ze", "so", "zo", //
    "ta", "da", "chi", "ji", "tsu", "tsu", "zu", "te", "de", "to",
    "do", // た だ ち ぢ っ つ づ て で と ど
    "na", "ni", "nu", "ne", "no", //
    "ha", "ba", "pa", "hi", "bi", "pi", "fu", "bu", "pu", "he", "be", "pe", "ho", "bo",
    "po", //
    "ma", "mi", "mu", "me", "mo", //
    "ya", "ya", "yu", "yu", "yo", "yo", // ゃ や ゅ ゆ ょ よ
    "ra", "ri", "ru", "re", "ro", //
    "wa", "wa", "wi", "we", "wo", "n", "vu", "ka",
    "ke", // ゎ わ ゐ ゑ を ん ゔ ゕ ゖ
];

const SMALL: [char; 12] = [
    'ぁ', 'ぃ', 'ぅ', 'ぇ', 'ぉ', 'っ', 'ゃ', 'ゅ', 'ょ', 'ゎ', 'ゕ', 'ゖ',
];

fn hiragana(c: char) -> Option<char> {
    match c {
        'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60),
        'ぁ'..='ゖ' => Some(c),
        _ => None,
    }
}

/// The word in Latin letters, or `None` when it has no kana.
pub(crate) fn romanize(word: &str) -> Option<String> {
    // Halfwidth katakana (ﾀﾛｳ) become ordinary katakana (タロウ).
    let normalized: String;
    let word = if word.chars().any(|c| ('\u{FF66}'..='\u{FF9F}').contains(&c)) {
        normalized = word.nfkc().collect();
        normalized.as_str()
    } else {
        word
    };

    if !word.chars().any(|c| hiragana(c).is_some()) {
        return None;
    }

    let mut latin = String::new();
    let mut double_next = false;

    for c in word.chars() {
        let Some(h) = hiragana(c) else {
            // The long vowel mark ー and anything else that is not kana.
            if c != 'ー' {
                latin.push_str(any_ascii::any_ascii_char(c));
            }
            continue;
        };
        let sound = HIRAGANA[(h as u32 - 0x3041) as usize];

        if h == 'っ' {
            double_next = true;
            continue;
        }

        if SMALL.contains(&h) && !latin.is_empty() {
            let small = sound;
            if matches!(h, 'ゃ' | 'ゅ' | 'ょ') && latin.ends_with('i') {
                // きゃ kya, しゃ sha, ちゃ cha, じゃ ja.
                latin.pop();
                if !(latin.ends_with("sh") || latin.ends_with("ch") || latin.ends_with('j')) {
                    latin.push('y');
                }
                latin.push_str(&small[1..]);
            } else {
                // ファ fa, ティ ti, ウィ wi: the small vowel replaces the vowel before it.
                if latin.ends_with(['a', 'i', 'u', 'e', 'o']) && small.len() == 1 {
                    latin.pop();
                    if latin.is_empty() {
                        latin.push('w');
                    }
                }
                latin.push_str(small);
            }
            continue;
        }

        if double_next {
            double_next = false;
            if sound.starts_with("ch") {
                latin.push('t');
            } else if let Some(first) = sound.chars().next().filter(|f| !"aiueon".contains(*f)) {
                latin.push(first);
            }
        }
        latin.push_str(sound);
    }

    Some(latin)
}
