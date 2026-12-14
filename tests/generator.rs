use std::sync::{Arc, Mutex};

use name_based_username_generator::{Name, NameOrder, NameParser, Separator, UsernameGenerator};

fn make() -> UsernameGenerator {
    UsernameGenerator::new()
}

#[test]
fn suggestions_follow_pattern_order() {
    assert_eq!(
        make().suggest("John Quincy Smith", 5),
        ["johnsmith", "jsmith", "johns", "johnqsmith", "smithjohn"]
    );
}

#[test]
fn separator() {
    assert_eq!(
        make().separator(Separator::Dot).suggest("John Smith", 3),
        ["john.smith", "j.smith", "john.s"]
    );
}

#[test]
fn skips_taken_usernames() {
    let generator = make().taken(|u| ["johnsmith", "jsmith"].contains(&u));
    assert_eq!(generator.generate("John Smith").unwrap(), "johns");
}

#[test]
fn adds_numbers_when_every_pattern_is_taken() {
    let generator = make()
        .patterns(["{first}{last}"])
        .taken(|u| ["johnsmith", "johnsmith1"].contains(&u));
    assert_eq!(generator.generate("John Smith").unwrap(), "johnsmith2");
}

#[test]
fn random_numbers_after_sequential_ones() {
    let generator = make()
        .seed(42)
        .patterns(["{first}{last}"])
        .taken(|u| u.strip_prefix("johnsmith").is_some_and(|n| n.len() <= 1));
    let username = generator.generate("John Smith").unwrap();
    let number = username.strip_prefix("johnsmith").unwrap();
    assert!(
        number.len() == 2 && number.bytes().all(|b| b.is_ascii_digit()),
        "{username}"
    );
}

#[test]
fn seed_makes_random_numbers_repeatable() {
    let generator = make().seed(7).patterns(["{first}"]).taken(|u| u.len() < 6);
    assert_eq!(generator.suggest("John", 3), generator.suggest("John", 3));
}

#[test]
fn errors_when_nothing_is_available() {
    let error = make()
        .max_attempts(20)
        .taken(|_| true)
        .generate("John Smith")
        .unwrap_err();
    assert_eq!(error.attempts, 20);
    assert_eq!(
        error.to_string(),
        "No available username for \"John Smith\" after 20 attempts."
    );
}

#[test]
fn skips_reserved_words() {
    assert_eq!(make().generate("Admin Smith").unwrap(), "adminsmith");
    assert!(!make().suggest("Admin", 3).contains(&"admin".to_string()));
    assert_eq!(
        make()
            .reserved(["JohnSmith"])
            .generate("John Smith")
            .unwrap(),
        "jsmith"
    );
}

#[test]
fn too_long_candidates_are_skipped_not_cut() {
    assert_eq!(
        make()
            .max_length(10)
            .generate("Maximiliano Fernández de Córdoba")
            .unwrap(),
        "mdecordoba"
    );
}

#[test]
fn long_name_is_cut_when_nothing_fits() {
    assert_eq!(
        make()
            .max_length(10)
            .generate("Wolfeschlegelsteinhausen")
            .unwrap(),
        "wolfeschle"
    );
}

#[test]
fn numbered_usernames_stay_within_max_length() {
    let generator = make()
        .max_length(8)
        .patterns(["{first}{last}"])
        .taken(|u| u == "johnsmit");
    assert_eq!(generator.generate("John Smith").unwrap(), "johnsmi1");
}

#[test]
fn min_length_skips_short_candidates() {
    assert_eq!(
        make().min_length(4).suggest("Alex Kim", 4),
        ["alexkim", "akim", "alexk", "kimalex"]
    );
}

#[test]
fn fallback_for_unusable_names() {
    assert_eq!(make().generate("🎉🎉").unwrap(), "user1");
    assert_eq!(
        make().fallback("member").generate("***").unwrap(),
        "member1"
    );
}

#[test]
#[should_panic(expected = "Fallback must contain at least one letter or digit.")]
fn empty_fallback_is_rejected() {
    let _ = make().fallback("!!");
}

#[test]
fn explicit_family_first_order() {
    assert_eq!(
        make()
            .order(NameOrder::FamilyFirst)
            .generate("Nagy János")
            .unwrap(),
        "janosnagy"
    );
}

#[test]
fn custom_patterns() {
    let generator = make()
        .separator(Separator::Underscore)
        .patterns(["{last}{sep}{initials}"]);
    assert_eq!(
        generator.generate("John Quincy Smith").unwrap(),
        "smith_jqs"
    );
}

#[test]
#[should_panic(expected = "Unknown placeholder \"{nope}\" in pattern \"{nope}\".")]
fn unknown_placeholder_is_rejected() {
    let _ = make().patterns(["{nope}"]);
}

#[test]
#[should_panic(expected = "At least one pattern is required.")]
fn empty_patterns_are_rejected() {
    let _ = make().patterns(Vec::<String>::new());
}

#[test]
fn configuration_is_a_cheap_clone() {
    let base = make();
    let dotted = base.clone().separator(Separator::Dot);
    assert_eq!(base.generate("John Smith").unwrap(), "johnsmith");
    assert_eq!(dotted.generate("John Smith").unwrap(), "john.smith");
}

#[test]
fn length() {
    assert_eq!(make().length(5, 8).suggest("Li Na", 2), ["nali1", "nali2"]);
    let generator = make().length(6, 8);
    assert!(
        generator
            .suggest("Muhammad Amirul Hakim bin Zulkifli", 10)
            .iter()
            .all(|u| (6..=8).contains(&u.len()))
    );
}

#[test]
fn short_names_are_padded_with_digits_to_min_length() {
    let username = make().seed(1).length(8, 20).generate("Li Na").unwrap();
    assert!(
        username.len() == 8 && username.starts_with("nali"),
        "{username}"
    );
}

#[test]
#[should_panic(expected = "Maximum length (4) must not be less than minimum length (6).")]
fn invalid_length_is_rejected() {
    let _ = make().length(6, 4);
}

#[test]
#[should_panic(expected = "Minimum length must be at least 1; got 0.")]
fn zero_min_length_is_rejected() {
    let _ = make().min_length(0);
}

#[test]
#[should_panic]
fn min_length_above_max_length_is_rejected() {
    let _ = make().min_length(25);
}

#[test]
fn batch_availability_check() {
    let calls = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let log = Arc::clone(&calls);
    let generator = make().taken_in(move |candidates: &[String]| {
        log.lock().unwrap().push(candidates.to_vec());
        candidates
            .iter()
            .filter(|c| {
                ["johnsmith", "jsmith", "JohnS"].contains(&c.as_str()) || c.as_str() == "johns"
            })
            .cloned()
            .collect::<Vec<_>>()
    });

    assert_eq!(generator.generate("John Smith").unwrap(), "smithjohn");
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].len(), 10);
}

#[test]
fn batch_results_are_compared_case_insensitively() {
    let generator = make().taken_in(|_: &[String]| ["JOHNSMITH"]);
    assert_eq!(generator.generate("John Smith").unwrap(), "jsmith");
}

#[test]
fn patronymic_patterns() {
    let generator = make()
        .separator(Separator::Underscore)
        .patronymic_patterns(["{first}{sep}{last}"]);
    assert_eq!(
        generator.generate("Ahmad Hakim bin Ismail").unwrap(),
        "ahmad_ismail"
    );
    assert_eq!(generator.generate("John Smith").unwrap(), "john_smith");
}

#[test]
fn patterns_apply_to_patronymic_names_too() {
    assert_eq!(
        make()
            .patterns(["{last}"])
            .generate("Ahmad Hakim bin Ismail")
            .unwrap(),
        "ismail"
    );
}

#[test]
fn skip_name_prefixes() {
    let generator = make().separator(Separator::Dot).skip_name_prefixes(true);
    assert_eq!(
        generator.generate("Mohd Faizal bin Wan Ahmad").unwrap(),
        "faizal.ahmad"
    );
    assert_eq!(generator.generate("Wan Nur Aina").unwrap(), "nur.aina");
}

#[test]
fn name_from_email() {
    assert_eq!(
        UsernameGenerator::name_from_email("john.smith+news@example.com"),
        "John Smith"
    );
    assert_eq!(
        UsernameGenerator::name_from_email("ahmad_hakim92@example.my"),
        "Ahmad Hakim"
    );
    assert_eq!(
        make()
            .generate(&UsernameGenerator::name_from_email(
                "John-Smith@example.com"
            ))
            .unwrap(),
        "johnsmith"
    );
}

#[test]
fn zero_suggestions() {
    assert!(make().suggest("John Smith", 0).is_empty());
}

#[test]
fn scripts_without_icu() {
    let generator = make().separator(Separator::Dot).length(1, 64);
    let cases = [
        ("Γιώργος Παπαδόπουλος", "giorgos.papadopoulos"),
        ("Ευάγγελος Μπαμπινιώτης", "evangelos.bampiniotis"),
        ("Дмитрий Иванов", "dmitry.ivanov"),
        ("Олександр Шевченко", "oleksandr.shevchenko"),
        ("Արամ Խաչատրյան", "aram.khachatryan"),
        ("राहुल शर्मा", "rahul.sharma"),
        ("सुरेश कृष्ण", "suresh.krishna"),
        ("சுரேஷ் முருகன்", "suresh.murugan"),
        ("しょうへい たなか", "tanaka.shohei"),
        ("がっこう まっちゃ", "matcha.gakko"),
        ("ティナ ファン", "fan.tina"),
        ("김민준", "minjun.kim"),
        ("王小明", "xiaoming.wang"),
    ];
    for (name, expected) in cases {
        assert_eq!(generator.generate(name).unwrap(), expected, "{name}");
    }
}

#[test]
fn parser_is_usable_alone() {
    let parsed = NameParser::new().parse("Dr. Ludwig van Beethoven", NameOrder::Auto);
    assert_eq!(parsed.given, "Ludwig");
    assert_eq!(parsed.family.as_deref(), Some("van Beethoven"));
}

#[test]
fn name_parts() {
    let cases = [
        ("Ahmad Hakim", "Ismail", "ahmad.ismail"),
        ("Ahmad Hakim", "bin Ismail", "ahmad.hakim"),
        ("Siti Aminah", "binti", "siti.aminah"),
        ("Muthu", "a/l Raman", "muthu.raman"),
        ("Wei Ming", "Tan", "weiming.tan"),
        ("Văn An", "Nguyễn", "an.nguyen"),
        ("小明", "王", "xiaoming.wang"),
        ("민준", "김", "minjun.kim"),
        ("たろう", "やまだ", "taro.yamada"),
        ("László", "Nagy", "laszlo.nagy"),
        ("Lee", "Kim", "lee.kim"),
        ("Ana", "García López", "ana.garcialopez"),
        ("Ludwig", "van Beethoven", "ludwig.vanbeethoven"),
        ("Dr. John", "Smith, PhD", "john.smith"),
        ("Abdul Rahman", "Yaacob", "abdulrahman.yaacob"),
        ("Siti", "", "siti"),
        ("", "Ismail", "ismail"),
        (" ", "", "user1"),
    ];
    let generator = make().separator(Separator::Dot);
    for (given, family, expected) in cases {
        assert_eq!(
            generator.generate(Name::parts(given, family)).unwrap(),
            expected,
            "{given} / {family}"
        );
    }
}

#[test]
fn name_parts_do_not_follow_name_order() {
    let generator = make().order(NameOrder::FamilyFirst);
    assert_eq!(
        generator.generate(Name::parts("László", "Nagy")).unwrap(),
        "laszlonagy"
    );
    assert_eq!(
        generator.suggest(Name::parts("John", "Smith"), 2),
        ["johnsmith", "jsmith"]
    );
    assert_eq!(
        generator
            .parse(Name::parts("John", "Smith"))
            .family
            .as_deref(),
        Some("Smith")
    );
}

#[test]
fn full_name_from_string() {
    let name = String::from("John Smith");
    assert_eq!(make().generate(&name).unwrap(), "johnsmith");
}

#[test]
fn unavailable_name_parts_are_named_in_the_message() {
    let error = make()
        .max_attempts(3)
        .taken(|_| true)
        .generate(Name::parts("John", "Smith"))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "No available username for \"John Smith\" after 3 attempts."
    );
}
