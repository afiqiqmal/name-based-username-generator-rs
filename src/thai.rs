//! Thai in the Royal Thai General System (RTGS), the spelling on Thai road signs: สมชาย is
//! "somchai", ประเสริฐ "prasoet". Thai script does not write every vowel, so the vowels between
//! consonants are inferred from the usual syllable shapes; a few rare spellings come out
//! differently from a dictionary. The same rules as the PHP package.

fn initial(c: char) -> Option<&'static str> {
    Some(match c {
        'ก' => "k",
        'ข' | 'ฃ' | 'ค' | 'ฅ' | 'ฆ' => "kh",
        'ง' => "ng",
        'จ' | 'ฉ' | 'ช' | 'ฌ' => "ch",
        'ซ' | 'ศ' | 'ษ' | 'ส' => "s",
        'ญ' | 'ย' => "y",
        'ฎ' | 'ด' => "d",
        'ฏ' | 'ต' => "t",
        'ฐ' | 'ฑ' | 'ฒ' | 'ถ' | 'ท' | 'ธ' => "th",
        'ณ' | 'น' => "n",
        'บ' => "b",
        'ป' => "p",
        'ผ' | 'พ' | 'ภ' => "ph",
        'ฝ' | 'ฟ' => "f",
        'ม' => "m",
        'ร' => "r",
        'ล' | 'ฬ' => "l",
        'ว' => "w",
        'ห' | 'ฮ' => "h",
        'อ' => "",
        _ => return None,
    })
}

fn final_sound(c: char) -> &'static str {
    match c {
        'ก' | 'ข' | 'ฃ' | 'ค' | 'ฅ' | 'ฆ' => "k",
        'ง' => "ng",
        'ญ' | 'ณ' | 'น' | 'ร' | 'ล' | 'ฬ' => "n",
        'บ' | 'ป' | 'ผ' | 'ฝ' | 'พ' | 'ฟ' | 'ภ' => "p",
        'ม' => "m",
        'ย' => "i",
        'ว' => "o",
        'ห' | 'อ' | 'ฮ' => "",
        _ => "t",
    }
}

fn is_consonant(c: char) -> bool {
    initial(c).is_some()
}

/// Vowel signs written after the consonant they follow in speech.
fn is_following(c: char) -> bool {
    matches!(
        c,
        'ะ' | 'ั' | 'า' | 'ำ' | 'ิ' | 'ี' | 'ึ' | 'ื' | 'ุ' | 'ู' | '็' | 'ๅ'
    )
}

/// Vowel signs written before the consonant they follow in speech.
fn is_leading(c: char) -> bool {
    matches!(c, 'เ' | 'แ' | 'โ' | 'ใ' | 'ไ')
}

/// Consonant pairs pronounced together: กร "kr", ปล "pl", ขว "khw".
const CLUSTERS: &[&str] = &[
    "กร", "กล", "กว", "ขร", "ขล", "ขว", "คร", "คล", "คว", "ตร", "ปร", "ปล", "พร", "พล", "ผล", "บร",
    "บล", "ฟร", "ฟล", "ดร",
];

/// Pairs with one silent or changed letter: หม "m", ศร "s", ทร "s", จร "ch".
fn special_cluster(pair: &str) -> Option<&'static str> {
    Some(match pair {
        "หง" => "ng",
        "หญ" | "หย" | "อย" => "y",
        "หน" => "n",
        "หม" => "m",
        "หร" => "r",
        "หล" => "l",
        "หว" => "w",
        "ศร" | "สร" | "ซร" | "ทร" => "s",
        "จร" => "ch",
        _ => return None,
    })
}

enum Token {
    Syllable {
        onset: String,
        vowel: &'static str,
        can_final: bool,
        needs_final: bool,
        open_final: &'static str,
    },
    Consonant(char),
    Text(String),
}

pub(crate) fn romanize(word: &str) -> String {
    resolve(tokenize(&prepare(word)))
}

/// Tone marks and repetition signs dropped, silent letters (marked ์) removed.
fn prepare(word: &str) -> Vec<char> {
    const SILENT: char = '์';
    let chars: Vec<char> = word
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{0E48}'..='\u{0E4B}' | '\u{0E4D}' | '\u{0E4E}' | 'ๆ' | 'ฯ'
            )
        })
        .collect();

    // จันทร์ is "chan", ศาสตร์ "sat", ลักษณ์ "lak": both letters before ์ are silent.
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let pair_silent = i > 0
            && is_consonant(chars[i - 1])
            && chars.get(i + 2) == Some(&SILENT)
            && ((is_consonant(chars[i]) && chars[i + 1] == 'ร')
                || (matches!(chars[i], 'ษ' | 'ส' | 'ศ') && chars[i + 1] == 'ณ'));
        if pair_silent {
            i += 3;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    // ศักดิ์ is "sak", วงศ์ "wong".
    let chars = out;
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if is_consonant(chars[i]) {
            if chars.get(i + 1) == Some(&SILENT) {
                i += 2;
                continue;
            }
            if matches!(chars.get(i + 1), Some('ิ' | 'ุ')) && chars.get(i + 2) == Some(&SILENT)
            {
                i += 3;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    // วัตร is "wat", สมุทร "samut", มิตร "mit", เพชร "phet": a final ร after a closing consonant is silent.
    let n = out.len();
    if n >= 3 && out[n - 1] == 'ร' {
        let silent = (matches!(out[n - 3], 'ั' | 'ุ') && is_consonant(out[n - 2]))
            || (out[n - 3] == 'ิ' && out[n - 2] == 'ต')
            || (n >= 4 && out[n - 4..n - 1] == ['เ', 'พ', 'ช']);
        if silent {
            out.pop();
        }
    }

    // สมบัติ is "sombat", วุฒิ "wut": a final short i or u after a closed syllable is silent.
    let n = out.len();
    if n >= 3
        && matches!(out[n - 1], 'ิ' | 'ุ')
        && matches!(out[n - 2], 'ต' | 'ธ' | 'ฒ')
        && matches!(out[n - 3], 'ั' | 'า' | 'ุ')
    {
        out.pop();
    }

    out.into_iter()
        .map(|c| match c {
            '๐'..='๙' => char::from(b'0' + (c as u32 - '๐' as u32) as u8),
            _ => c,
        })
        .collect()
}

/// Syllables that have a written vowel, and the consonants between them that don't.
fn tokenize(chars: &[char]) -> Vec<Token> {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if c == 'ฤ' || c == 'ฦ' {
            tokens.push(Token::Syllable {
                onset: if c == 'ฤ' { "r" } else { "l" }.to_string(),
                vowel: if c == 'ฤ' { "i" } else { "ue" },
                can_final: true,
                needs_final: false,
                open_final: "",
            });
            i += 1;
        } else if is_leading(c) && is_consonant(at(i + 1)) {
            let (onset, j) = onset(chars, i + 1, true);
            let (vowel, can_final, j) = leading_vowel(c, chars, j);
            tokens.push(Token::Syllable {
                onset,
                vowel,
                can_final,
                needs_final: false,
                open_final: "",
            });
            i = j;
        } else if let Some(sound) = initial(c) {
            let (onset, j) = onset(chars, i, false);
            if let Some((vowel, can_final, needs_final, j)) = following_vowel(chars, j) {
                tokens.push(Token::Syllable {
                    onset,
                    vowel,
                    can_final,
                    needs_final,
                    open_final: "",
                });
                i = j;
            } else if at(i + 1) == 'ร' && at(i + 2) == 'ร' && !bears_vowel(chars, i + 3) {
                // กรรม "kam", วรรณ "wan": รร is the vowel a, and n when nothing follows.
                tokens.push(Token::Syllable {
                    onset: sound.to_string(),
                    vowel: "a",
                    can_final: true,
                    needs_final: true,
                    open_final: "n",
                });
                i += 3;
            } else if at(i + 1) == 'ว' && is_consonant(at(i + 2)) && !bears_vowel(chars, i + 3) {
                // สวน "suan", ควร "khuan": ว between consonants is the vowel ua.
                tokens.push(Token::Syllable {
                    onset: sound.to_string(),
                    vowel: "ua",
                    can_final: true,
                    needs_final: true,
                    open_final: "",
                });
                i += 2;
            } else {
                tokens.push(Token::Consonant(c));
                i += 1;
            }
        } else {
            tokens.push(Token::Text(if is_following(c) {
                String::new()
            } else {
                c.to_string()
            }));
            i += 1;
        }
    }

    tokens
}

/// Spells the syllables, and gives the consonants without a written vowel their vowel: the
/// first one closes the syllable before it, the others pair up as "o" syllables (สมพร "somphon")
/// with "a" for one left over (สมร "samon", กาญจนา "kanchana").
fn resolve(tokens: Vec<Token>) -> String {
    let mut out = String::new();
    let mut tokens = tokens.into_iter().peekable();

    while let Some(token) = tokens.next() {
        let syllable = match token {
            Token::Text(text) => {
                out.push_str(&text);
                continue;
            }
            Token::Consonant(c) => {
                let mut run = vec![c];
                collect_run(&mut tokens, &mut run);
                let at_end = !matches!(tokens.peek(), Some(Token::Syllable { .. }));
                out.push_str(&bare_consonants(&run, at_end));
                continue;
            }
            Token::Syllable { .. } => token,
        };

        let Token::Syllable {
            onset,
            vowel,
            can_final,
            needs_final,
            open_final,
        } = syllable
        else {
            unreachable!()
        };

        let mut run = Vec::new();
        collect_run(&mut tokens, &mut run);
        let at_end = !matches!(tokens.peek(), Some(Token::Syllable { .. }));

        let takes_final = !run.is_empty()
            && can_final
            && (!at_end || run.len() % 2 == 1 || run.len() >= 4 || needs_final);

        out.push_str(&onset);
        out.push_str(vowel);
        if takes_final {
            out.push_str(final_sound(run.remove(0)));
        } else {
            out.push_str(open_final);
        }
        out.push_str(&bare_consonants(&run, at_end));
    }

    out
}

fn collect_run(tokens: &mut std::iter::Peekable<std::vec::IntoIter<Token>>, run: &mut Vec<char>) {
    while let Some(Token::Consonant(c)) = tokens.peek() {
        run.push(*c);
        tokens.next();
    }
}

fn bare_consonants(run: &[char], at_end: bool) -> String {
    let mut out = String::new();
    let mut run = run;

    // At the end of a word an odd one out comes first (สมร "samon"); before a vowel, last (วงศ์สวัสดิ์ "wongsawat").
    if at_end && run.len() % 2 == 1 {
        out.push_str(initial(run[0]).unwrap_or(""));
        out.push('a');
        run = &run[1..];
    }

    while run.len() >= 2 {
        out.push_str(initial(run[0]).unwrap_or(""));
        out.push('o');
        out.push_str(final_sound(run[1]));
        run = &run[2..];
    }

    if let Some(&c) = run.first() {
        out.push_str(initial(c).unwrap_or(""));
        out.push('a');
    }

    out
}

/// The first consonant or consonant pair of a syllable.
fn onset(chars: &[char], i: usize, leading: bool) -> (String, usize) {
    if let Some(&second) = chars.get(i + 1)
        && (leading || bears_vowel(chars, i + 2))
    {
        let pair: String = [chars[i], second].iter().collect();
        if let Some(sound) = special_cluster(&pair) {
            return (sound.to_string(), i + 2);
        }
        if CLUSTERS.contains(&pair.as_str()) {
            let sound = format!(
                "{}{}",
                initial(chars[i]).unwrap_or(""),
                initial(second).unwrap_or("")
            );
            return (sound, i + 2);
        }
    }

    (initial(chars[i]).unwrap_or("").to_string(), i + 1)
}

/// The vowel, whether a final consonant may follow, whether one must, and the next position.
fn following_vowel(chars: &[char], i: usize) -> Option<(&'static str, bool, bool, usize)> {
    let next = chars.get(i + 1).copied().unwrap_or('\0');

    Some(match chars.get(i).copied()? {
        'ั' if next == 'ว' => ("ua", true, false, i + 2),
        'ั' => ("a", true, true, i + 1),
        'ะ' => ("a", false, false, i + 1),
        'า' | 'ๅ' => ("a", true, false, i + 1),
        'ำ' => ("am", false, false, i + 1),
        'ิ' | 'ี' => ("i", true, false, i + 1),
        'ึ' => ("ue", true, false, i + 1),
        'ื' => ("ue", true, false, if next == 'อ' { i + 2 } else { i + 1 }),
        'ุ' | 'ู' => ("u", true, false, i + 1),
        '็' => ("o", true, false, i + 1),
        'อ' if !is_following(next) => ("o", true, false, i + 1),
        _ => return None,
    })
}

/// The vowel, whether a final consonant may follow, and the next position.
fn leading_vowel(lead: char, chars: &[char], i: usize) -> (&'static str, bool, usize) {
    let a = chars.get(i).copied().unwrap_or('\0');
    let b = chars.get(i + 1).copied().unwrap_or('\0');

    match lead {
        'เ' => match (a, b) {
            ('า', 'ะ') => ("o", false, i + 2),
            ('า', _) => ("ao", false, i + 1),
            ('ี', 'ย') => ("ia", true, i + 2),
            ('ื', 'อ') => ("uea", true, i + 2),
            ('ิ', _) => ("oe", true, i + 1),
            ('อ', _) => ("oe", false, i + 1),
            ('ย', _) if !bears_vowel(chars, i + 1) => ("oei", false, i + 1),
            ('ะ', _) => ("e", false, i + 1),
            ('็', _) => ("e", true, i + 1),
            _ => ("e", true, i),
        },
        'แ' => match a {
            'ะ' => ("ae", false, i + 1),
            '็' => ("ae", true, i + 1),
            _ => ("ae", true, i),
        },
        'โ' if a == 'ะ' => ("o", false, i + 1),
        'โ' => ("o", true, i),
        // ไทย is "thai": a ย after ไ is silent.
        _ if a == 'ย' && !bears_vowel(chars, i + 1) => ("ai", false, i + 1),
        _ => ("ai", false, i),
    }
}

/// Whether the consonant before `i` has a vowel sign after it.
fn bears_vowel(chars: &[char], i: usize) -> bool {
    match chars.get(i) {
        Some(&c) if is_following(c) => true,
        Some('อ') => !chars.get(i + 1).is_some_and(|&n| is_following(n)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::romanize;

    #[test]
    fn names() {
        let cases = [
            ("สมชาย", "somchai"),
            ("ศิริพร", "siriphon"),
            ("สุภาพร", "suphaphon"),
            ("กาญจนา", "kanchana"),
            ("วงศ์สวัสดิ์", "wongsawat"),
            ("ชินวัตร", "chinwat"),
            ("ยิ่งลักษณ์", "yinglak"),
            ("พิมพ์ชนก", "phimchanok"),
            ("สมบัติ", "sombat"),
            ("ณัฐวุฒิ", "natwut"),
            ("จันทร์โอชา", "chanocha"),
            ("ประเสริฐ", "prasoet"),
            ("สวน", "suan"),
            ("ไทย", "thai"),
            ("วรรณา", "wanna"),
            ("กรรม", "kam"),
            ("เพชร", "phet"),
            ("ฤทธิ์", "rit"),
            ("แซ่ตั้ง", "saetang"),
            ("รัตนกร", "ratnakon"),
        ];
        for (thai, latin) in cases {
            assert_eq!(romanize(thai), latin, "{thai}");
        }
    }
}
