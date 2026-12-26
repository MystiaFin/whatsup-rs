// what is kept of a password. guessing it from there takes long for each try
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

// what owasp asks of this hash, a fraction of a second for one password
const ROUNDS: u32 = 600_000;

pub fn hash(password: &str) -> Result<String, String> {
    let mut salt = [0; 16];
    getrandom::fill(&mut salt).map_err(|error| error.to_string())?;

    Ok(write(ROUNDS, &salt, &stretch(password, &salt, ROUNDS)))
}

pub fn fits(password: &str, stored: &str) -> bool {
    let mut parts = stored.split('$');

    let (Some(rounds), Some(salt), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let (Ok(rounds), Some(salt)) = (rounds.parse(), read_hex(salt)) else {
        return false;
    };

    write(rounds, &salt, &stretch(password, &salt, rounds)) == stored
}

// pbkdf2 with one block, rfc 8018
fn stretch(password: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    let keyed = Hmac::<Sha256>::new_from_slice(password.as_bytes()).expect("failed to take a key of any length");
    let sign = |words: &[u8]| -> [u8; 32] {
        let mut keyed = keyed.clone();
        keyed.update(words);

        keyed.finalize().into_bytes().into()
    };

    let mut last = sign(&[salt, &[0, 0, 0, 1]].concat());
    let mut sum = last;

    for _ in 1..rounds {
        last = sign(&last);

        for (total, byte) in sum.iter_mut().zip(last) {
            *total ^= byte;
        }
    }

    sum
}

// the rounds stand in front, so there can be more of them one day
fn write(rounds: u32, salt: &[u8], hash: &[u8]) -> String {
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };

    format!("{rounds}${}${}", hex(salt), hex(hash))
}

fn read_hex(digits: &str) -> Option<Vec<u8>> {
    digits
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_as_everyone_else_does() {
        // the known answer for "password", "salt" and 4096 rounds
        let known = "4096$73616c74$c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a";

        assert_eq!(write(4096, b"salt", &stretch("password", b"salt", 4096)), known);
        assert!(fits("password", known));
        assert!(!fits("Password", known));
        assert!(!fits("password", "nonsense"));
    }

    #[test]
    fn the_same_password_is_never_stored_the_same_way() {
        let stored = hash("one two three").unwrap();

        assert!(fits("one two three", &stored));
        assert!(!stored.contains("one"));
        assert_ne!(stored, hash("one two three").unwrap());
    }
}
