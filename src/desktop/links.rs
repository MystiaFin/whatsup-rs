use std::path::PathBuf;

// one link per line, lines that start with # are comments
pub fn read_files(list: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();

    for line in list.lines() {
        let Some(link) = line.trim().strip_prefix("file://") else {
            continue;
        };

        // a host can come before the path, like file://laptop/home
        let Some(start) = link.find('/') else {
            continue;
        };

        files.push(PathBuf::from(decode(&link[start..])));
    }

    files
}

// spaces and other special letters arrive as %20 and the like
fn decode(text: &str) -> String {
    let mut decoded = Vec::new();
    let mut rest = text.as_bytes();

    while let Some((&first, after)) = rest.split_first() {
        let value = after
            .get(..2)
            .filter(|_| first == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        decoded.push(value.unwrap_or(first));
        rest = if value.is_some() { &after[2..] } else { after };
    }

    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_files_in_a_list_of_links() {
        let list = "# from a file manager\r\nfile:///home/me/My%20Photo%C3%A9.png\r\n\
                    file://host/tmp/a%2\r\nhttps://x\r\n";

        assert_eq!(
            read_files(list),
            [PathBuf::from("/home/me/My Photo\u{e9}.png"), PathBuf::from("/tmp/a%2")]
        );
    }
}
