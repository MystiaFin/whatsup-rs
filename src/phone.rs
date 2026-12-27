// all codes with less than three digits
const SHORT_CODES: [&str; 46] = [
    "1", "7", "20", "27", "30", "31", "32", "33", "34", "36", "39", "40", "41", "43", "44", "45",
    "46", "47", "48", "49", "51", "52", "53", "54", "55", "56", "57", "58", "60", "61", "62", "63",
    "64", "65", "66", "81", "82", "84", "86", "90", "91", "92", "93", "94", "95", "98",
];
const MOST_IN_GROUP: usize = 4;

// "+62 812-0000-0000" from digits only. every digit stays at its place
pub fn format_phone(digits: &str) -> String {
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return format!("+{digits}");
    }

    let code = country_code(digits);
    let rest = &digits[code.len()..];

    if rest.is_empty() {
        return format!("+{digits}");
    }

    // the first groups have three digits, as many as are needed for the others to have four
    let group_count = rest.len().div_ceil(MOST_IN_GROUP);
    let short_count = group_count * MOST_IN_GROUP - rest.len();

    // too short to be divided
    if short_count > group_count || group_count < 2 {
        return format!("+{code} {rest}").trim_end().into();
    }

    let (short, long) = rest.split_at(short_count * (MOST_IN_GROUP - 1));
    let short = short.as_bytes().chunks(MOST_IN_GROUP - 1);
    let long = long.as_bytes().chunks(MOST_IN_GROUP);
    let groups: Vec<_> = short.chain(long).map(String::from_utf8_lossy).collect();

    format!("+{code} {}", groups.join("-"))
}

// of a whole number in digits
pub fn country_code(digits: &str) -> &str {
    let length = SHORT_CODES
        .iter()
        .find(|code| digits.starts_with(*code))
        .map_or(3, |code| code.len());

    digits.get(..length).unwrap_or(digits)
}

// a part of a name, or of a number however it is written. wanted has small letters
pub fn is_in_name(name: &str, wanted: &str) -> bool {
    let is_number = wanted.chars().all(|letter| letter.is_ascii_digit() || "+-() ".contains(letter));

    if name.to_lowercase().contains(wanted) {
        return true;
    }

    let digits = |text: &str| -> String { text.chars().filter(char::is_ascii_digit).collect() };
    let wanted = digits(wanted);

    is_number && name.starts_with('+') && !wanted.is_empty() && digits(name).contains(&wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_grouped_like_on_the_phone() {
        for (digits, expected) in [
            ("6281200000000", "+62 812-0000-0000"),
            ("12025550143", "+1 202-555-0143"),
            ("6512345678", "+65 1234-5678"),
            ("33123456789", "+33 123-456-789"),
            ("351912345678", "+351 912-345-678"),
            ("1", "+1"),
            ("12", "+1 2"),
            ("6212345", "+62 12345"),
            ("", "+"),
            ("35", "+35"),
        ] {
            assert_eq!(format_phone(digits), expected);
        }
    }

    #[test]
    fn no_digit_is_lost() {
        let all = "628123456789012345";

        for length in 1..all.len() {
            let written = format_phone(&all[..length]);
            let digits: String = written.chars().filter(char::is_ascii_digit).collect();

            assert_eq!(digits, all[..length]);
        }
    }

    #[test]
    fn a_number_is_found_however_it_is_written() {
        let name = "+62 812-0000-0000";

        assert!(is_in_name(name, "6281200"));
        assert!(is_in_name(name, "+62 8120"));
        assert!(is_in_name("Ana 2", "ana"));
        assert!(!is_in_name(name, "ana 62"));
        assert!(!is_in_name("Ana 2 0", "20"));
        assert!(!is_in_name(name, "+".repeat(2).as_str()));
    }
}
