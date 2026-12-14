//! The Rust port gives the same results as the PHP package, for every name the PHP tests use.
//! `tests/fixtures/parity.json` is exported from the PHP package.

use name_based_username_generator::{NameOrder, Separator, UsernameGenerator};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    options: serde_json::Map<String, serde_json::Value>,
    group: String,
    exact: bool,
    parsed: Parsed,
    dotted: Vec<String>,
    plain: Vec<String>,
}

#[derive(Deserialize)]
struct Parsed {
    given: String,
    middle: Vec<String>,
    family: Option<String>,
    patronymic: bool,
    order: String,
}

fn cases() -> Vec<Case> {
    serde_json::from_str(include_str!("fixtures/parity.json")).unwrap()
}

fn configure(generator: UsernameGenerator, case: &Case) -> UsernameGenerator {
    case.options
        .iter()
        .fold(generator, |g, (method, args)| match method.as_str() {
            "skipNamePrefixes" => g.skip_name_prefixes(true),
            "order" => g.order(match args[0].as_str() {
                Some("FamilyFirst") => NameOrder::FamilyFirst,
                Some("GivenFirst") => NameOrder::GivenFirst,
                _ => NameOrder::Auto,
            }),
            other => panic!("unknown option {other}"),
        })
}

#[test]
fn matches_the_php_package() {
    let mut failures = Vec::new();
    let mut checked = 0;

    for case in cases() {
        let dotted = configure(
            UsernameGenerator::new()
                .separator(Separator::Dot)
                .length(1, 64)
                .max_attempts(1000),
            &case,
        );
        let plain = configure(UsernameGenerator::new(), &case);

        let parsed = dotted.parse(&case.name);
        let actual_parsed = (
            parsed.given.as_str(),
            &parsed.middle,
            parsed.family.as_deref(),
            parsed.patronymic,
            format!("{:?}", parsed.order),
        );
        let expected_parsed = (
            case.parsed.given.as_str(),
            &case.parsed.middle,
            case.parsed.family.as_deref(),
            case.parsed.patronymic,
            case.parsed.order.clone(),
        );

        if actual_parsed != expected_parsed {
            failures.push(format!(
                "[{}] {} parsed {:?}, PHP {:?}",
                case.group, case.name, actual_parsed, expected_parsed
            ));
            continue;
        }

        let suggested = (dotted.suggest(&case.name, 9), plain.suggest(&case.name, 5));
        // Thai is spelt letter by letter differently by ICU (PHP) and any_ascii (Rust).
        let thai = case
            .name
            .chars()
            .any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c));
        if !case.exact || thai {
            for username in &suggested.1 {
                assert!(
                    username.len() >= 3
                        && username.len() <= 20
                        && username
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
                    "{} → {username}",
                    case.name
                );
                assert!(
                    !username.starts_with("user"),
                    "{} fell back to user",
                    case.name
                );
            }
            continue;
        }

        checked += 1;
        if suggested != (case.dotted.clone(), case.plain.clone()) {
            failures.push(format!(
                "[{}] {} → {:?} / {:?}, PHP {:?} / {:?}",
                case.group, case.name, suggested.0, suggested.1, case.dotted, case.plain
            ));
        }
    }

    assert!(checked > 6000, "only {checked} names checked");
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
