use std::sync::{Arc, Mutex};

use name_based_username_generator::{
    ChineseDialect, Name, NameOrder, NameParser, Separator, UsernameGenerator,
};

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

#[test]
fn display_names_and_initials() {
    let generator = UsernameGenerator::new();
    let cases: [(Name, &str, &str); 8] = [
        (
            "Muhammad Amirul Hakim bin Zulkifli".into(),
            "Amirul Hakim",
            "AH",
        ),
        ("DR. JOHN QUINCY SMITH".into(), "John Smith", "JS"),
        ("ludwig van beethoven".into(), "Ludwig van Beethoven", "LV"),
        ("siobhán o'brien".into(), "Siobhán O'Brien", "SO"),
        ("山田 太郎".into(), "山田太郎", "YT"),
        ("Иванов Иван Иванович".into(), "Иван Иванов", "II"),
        ("นายสมชาย ใจดี".into(), "สมชาย ใจดี", "SC"),
        (
            Name::parts("AHMAD HAKIM", "bin ismail"),
            "Ahmad Hakim",
            "AH",
        ),
    ];
    for (name, display, initials) in cases {
        assert_eq!(generator.display_name(name), display, "{name}");
        assert_eq!(generator.initials(name, 2), initials, "{name}");
    }
    assert_eq!(generator.initials("John Quincy Smith", 3), "JQS");
    assert_eq!(generator.initials("John Quincy Smith", 1), "J");
}

#[test]
#[should_panic(expected = "Initials length must be at least 1; got 0.")]
fn initials_length_must_be_positive() {
    UsernameGenerator::new().initials("John Smith", 0);
}

#[test]
fn email_addresses() {
    let generator = UsernameGenerator::new()
        .separator(Separator::Dot)
        .taken(|address| ["ahmad.hakim@example.com", "a.hakim@example.com"].contains(&address));

    assert_eq!(
        generator.email("Ahmad Hakim", " @Example.COM").unwrap(),
        "ahmad.h@example.com"
    );
    assert_eq!(
        generator.suggest_emails("Ahmad Hakim", "example.com", 2),
        ["ahmad.h@example.com", "hakim.ahmad@example.com"]
    );
}

#[test]
fn email_addresses_checked_in_batches() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let generator = UsernameGenerator::new().separator(Separator::Dot).taken_in(
        move |addresses: &[String]| {
            *seen.lock().unwrap() = addresses.to_vec();
            ["AHMAD.HAKIM@EXAMPLE.COM"]
        },
    );

    assert_eq!(
        generator.email("Ahmad Hakim", "example.com").unwrap(),
        "a.hakim@example.com"
    );
    assert_eq!(asked.lock().unwrap()[0], "ahmad.hakim@example.com");
}

#[test]
#[should_panic(expected = "Email domain must look like \"example.com\"; got \"not a domain\".")]
fn invalid_email_domain_is_rejected() {
    let _ = UsernameGenerator::new().email("John Smith", "not a domain");
}

#[test]
fn checks_a_typed_username() {
    let generator = UsernameGenerator::new()
        .separator(Separator::Dot)
        .taken(|u| ["ahmad.hakim", "ahmadhakim", "ahmadhakim1"].contains(&u));
    let cases: [(&str, bool, &[&str], &[&str]); 8] = [
        ("Free.Name", true, &[], &[]),
        (
            "Ahmad.Hakim",
            false,
            &["\"ahmad.hakim\" is already taken."],
            &["ahmad.hakim1", "ahmad.hakim2", "ahmad.hakim3"],
        ),
        (
            "ahmad hakim",
            false,
            &["Use only letters a-z, digits, \".\", \"_\" and \"-\"; remove spaces."],
            &["ahmadhakim2", "ahmadhakim3", "ahmadhakim4"],
        ),
        (
            "Ahmád@x",
            false,
            &["Use only letters a-z, digits, \".\", \"_\" and \"-\"; remove \"á\", \"@\"."],
            &["ahmadx", "ahmadx1", "ahmadx2"],
        ),
        (
            "ahmad.hakim.the.great.one",
            false,
            &["Use at most 20 characters; this has 25."],
            &[
                "ahmad.hakim.the.grea",
                "ahmad.hakim.the.gre1",
                "ahmad.hakim.the.gre2",
            ],
        ),
        (
            ".ahmad..",
            false,
            &[
                "Start and end with a letter or digit.",
                "Don't put \".\", \"_\" or \"-\" next to each other.",
            ],
            &["ahmad", "ahmad1", "ahmad2"],
        ),
        (
            "admin",
            false,
            &["\"admin\" is reserved."],
            &["admin1", "admin2", "admin3"],
        ),
        (
            "",
            false,
            &["Use at least 3 characters; this has 0."],
            &["a.hakim", "ahmad.h", "hakim.ahmad"],
        ),
    ];
    for (input, available, problems, suggestions) in cases {
        let check = generator.check(input, Some("Ahmad Hakim".into()), 3);
        assert_eq!(check.available, available, "{input}");
        assert_eq!(check.problems, problems, "{input}");
        assert_eq!(check.suggestions, suggestions, "{input}");
    }
}

#[test]
fn check_suggests_from_the_name_after_numbers_one_to_nine() {
    let generator = UsernameGenerator::new()
        .separator(Separator::Dot)
        .taken(|u| {
            u.strip_prefix("ahmad.hakim")
                .is_some_and(|rest| rest.len() <= 1)
        });

    assert_eq!(
        generator
            .check("ahmad.hakim", Some("Ahmad Hakim".into()), 2)
            .suggestions,
        ["a.hakim", "ahmad.h"]
    );
}

#[test]
fn check_without_a_name() {
    let generator = UsernameGenerator::new().taken(|u| u == "johnsmith");

    assert_eq!(
        generator.check("johnsmith", None, 2).suggestions,
        ["johnsmith1", "johnsmith2"]
    );
    assert_eq!(
        generator.check("johnsmith", None, 0).suggestions,
        Vec::<String>::new()
    );
}

#[test]
fn chinese_dialects() {
    let cases = [
        ("陈小明", "xiaomingchen", "xiaomingtan", "xiaomingchan"),
        ("陳小明", "xiaomingchen", "xiaomingtan", "xiaomingchan"),
        ("黄伟", "weihuang", "weing", "weiwong"),
        ("欧阳娜娜", "nanaouyang", "nanaouyang", "nanaauyong"),
        (
            "Chen Xiaoming",
            "chenxiaoming",
            "chenxiaoming",
            "chenxiaoming",
        ),
    ];
    for (name, mandarin, hokkien, cantonese) in cases {
        let make = |dialect| make().chinese_dialect(dialect).generate(name).unwrap();
        assert_eq!(make(ChineseDialect::Mandarin), mandarin);
        assert_eq!(make(ChineseDialect::Hokkien), hokkien);
        assert_eq!(make(ChineseDialect::Cantonese), cantonese);
    }
    assert_eq!(
        make()
            .chinese_dialect(ChineseDialect::Hokkien)
            .initials("陈小明", 2),
        "TX"
    );
}

#[test]
fn blocked_words() {
    assert_eq!(
        make().suggest("Ana Lopez", 3),
        ["alopez", "lopezana", "ana"]
    );
    assert_eq!(make().generate("Susan Allen").unwrap(), "susanallen");
    assert_eq!(make().generate("Dick Smith").unwrap(), "dicksmith");
    assert_eq!(
        make()
            .separator(Separator::Dot)
            .generate("Katarzyna Zieliński")
            .unwrap(),
        "katarzyna.zielinski"
    );
    assert_eq!(
        make()
            .blocked_words(["JOHNS"])
            .generate("John Smith")
            .unwrap(),
        "jsmith"
    );
    assert_eq!(
        make()
            .blocked_words(Vec::<String>::new())
            .generate("Ana Lopez")
            .unwrap(),
        "analopez"
    );
}

#[test]
fn check_finds_offensive_words() {
    let problem = "Choose a username without offensive words.";
    let cases = [
        ("fuckyou", None, true),
        ("john.dick", None, true),
        ("sh1t.happens", None, true),
        ("a.nal", None, true),
        ("nazi88", None, true),
        ("pukimak123", None, true),
        ("susan.allen", None, false),
        ("dick.smith", Some("Dick Smith"), false),
        ("dick.smith", Some("John Smith"), true),
    ];
    for (username, name, offensive) in cases {
        let check = make().check(username, name.map(Name::from), 2);
        assert_eq!(
            check.problems.iter().any(|p| p == problem),
            offensive,
            "{username}"
        );
    }
}

#[test]
fn generate_many_gives_each_name_its_own_username() {
    let generator = make()
        .separator(Separator::Dot)
        .taken(|u| u == "ahmad.hakim");

    assert_eq!(
        generator
            .generate_many([
                Name::from("Ahmad Hakim"),
                Name::from("Ahmad Hakim"),
                Name::parts("Ahmad", "Hakim"),
                Name::from("Siti Aminah"),
            ])
            .unwrap(),
        ["a.hakim", "ahmad.h", "hakim.ahmad", "siti.aminah"]
    );
    assert!(make().generate_many(Vec::<&str>::new()).unwrap().is_empty());
}

#[test]
fn generate_many_with_batch_check() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let generator = make()
        .separator(Separator::Dot)
        .taken_in(move |candidates: &[String]| {
            seen.lock().unwrap().push(candidates.to_vec());
            ["ahmad.hakim"]
        });

    assert_eq!(
        generator
            .generate_many(["Ahmad Hakim", "Ahmad Hakim"])
            .unwrap(),
        ["a.hakim", "ahmad.h"]
    );
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert!(!asked[1].contains(&"a.hakim".to_string()));
}

#[test]
fn cutting_and_numbering_do_not_leave_a_blocked_word() {
    let suggestions = make().max_length(10).suggest("Bianca Nalbandian", 20);
    assert_eq!(suggestions.len(), 20);
    assert!(
        !suggestions.iter().any(|s| s
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .ends_with("anal")),
        "{suggestions:?}"
    );
    let joined = make().patterns(["{first}{last}"]);
    assert_eq!(
        joined
            .clone()
            .max_length(9)
            .generate("Bianca Nalbandian")
            .unwrap(),
        "biancana"
    );
    // A blocked word inside one part of the name is still allowed after cutting.
    assert_eq!(
        joined.max_length(7).generate("Dick Smith").unwrap(),
        "dicksmi"
    );
}

#[test]
fn a_blocked_word_across_two_middle_names_is_not_allowed() {
    let suggestions = make().suggest("Ali Ana Lim bin Omar", 9);
    assert!(!suggestions.contains(&"analim".to_string()));
}

#[test]
fn minimum_length_far_beyond_the_name() {
    let username = make().length(15, 20).generate("Al").unwrap();
    assert!((15..=20).contains(&username.len()), "{username}");
    assert!(username.starts_with("al"), "{username}");
}

#[test]
fn superscript_and_circled_numbers_are_left_out() {
    assert_eq!(make().generate("John Smith ²").unwrap(), "johnsmith");
    assert_eq!(make().generate("①②③").unwrap(), "user1");
}

#[test]
fn display_name_capitalizes_only_first_letters() {
    for (name, shown) in [
        ("ﬁona ﬂynn", "Fiona Flynn"),
        ("İLKAY Ray", "I\u{307}lkay Ray"),
        ("ß Weiss", "Ss Weiss"),
    ] {
        assert_eq!(make().display_name(name), shown);
    }
}

#[test]
fn check_only_suggests_usernames_it_accepts() {
    let generator = make().taken(|username| username == "naz");
    let suggestions = generator.check("naz", Some("Naz".into()), 5).suggestions;
    assert_eq!(suggestions.len(), 5);
    for suggestion in suggestions {
        let check = generator.check(&suggestion, Some("Naz".into()), 0);
        assert!(check.problems.is_empty(), "{suggestion}");
    }
}

#[test]
fn check_numbers_a_long_username_without_leaving_a_blocked_word() {
    let name = "Mohammed bin Salman Al Saud";
    let suggestions = make()
        .check("mohammedbinsalmanalsaud", Some(name.into()), 9)
        .suggestions;
    assert_eq!(suggestions.len(), 9);
    for suggestion in suggestions {
        let check = make().check(&suggestion, Some(name.into()), 0);
        assert!(check.problems.is_empty(), "{suggestion}");
    }
}
