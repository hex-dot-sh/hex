//! Forms as `Http.Request.formData` reads them (T129, D104), like the
//! `FormData` of JavaScript's `request.formData()`: the fields of an
//! `application/x-www-form-urlencoded` body, or the text fields of a
//! `multipart/form-data` one. A file field of a multipart form is left
//! out; its name and file come with a later task.

/// The fields of a body sent with `content_type`, in order, or why they
/// cannot be read.
pub fn fields(content_type: &str, body: &[u8]) -> Result<Vec<(String, String)>, String> {
    let kind = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match kind.as_str() {
        "application/x-www-form-urlencoded" => Ok(urlencoded(body)),
        "multipart/form-data" => {
            let boundary = parameter(content_type, "boundary")
                .ok_or("the multipart form has no boundary in its content-type")?;
            multipart(&boundary, body)
        }
        "" => Err("the request has no content-type: a form is \
                   application/x-www-form-urlencoded or multipart/form-data"
            .to_string()),
        other => Err(format!(
            "content-type {other} is not a form: a form is \
             application/x-www-form-urlencoded or multipart/form-data"
        )),
    }
}

/// The parameter `name` of a header value such as `multipart/form-data;
/// boundary="x"`.
fn parameter(value: &str, name: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|part| {
        let (key, found) = part.split_once('=')?;
        if !key.trim().eq_ignore_ascii_case(name) {
            return None;
        }
        let found = found.trim();
        Some(
            found
                .strip_prefix('"')
                .and_then(|f| f.strip_suffix('"'))
                .unwrap_or(found)
                .to_string(),
        )
    })
}

/// `a=1&b=x+y`, with `+` as a space and `%XX` escapes decoded, as WHATWG's
/// `application/x-www-form-urlencoded` parser.
fn urlencoded(body: &[u8]) -> Vec<(String, String)> {
    body.split(|b| *b == b'&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let at = pair.iter().position(|b| *b == b'=');
            let (name, value) = match at {
                Some(at) => (&pair[..at], &pair[at + 1..]),
                None => (pair, &[][..]),
            };
            (decode(name), decode(value))
        })
        .collect()
}

fn decode(text: &[u8]) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match text[i] {
            b'+' => out.push(b' '),
            b'%' => match (
                text.get(i + 1).and_then(|b| hex(*b)),
                text.get(i + 2).and_then(|b| hex(*b)),
            ) {
                (Some(hi), Some(lo)) => {
                    out.push((hi * 16 + lo) as u8);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The text fields of a `multipart/form-data` body (RFC 7578).
fn multipart(boundary: &str, body: &[u8]) -> Result<Vec<(String, String)>, String> {
    if boundary.is_empty() || boundary.len() > 70 {
        return Err("the multipart form's boundary is not valid".to_string());
    }
    let delimiter = format!("--{boundary}").into_bytes();
    let mut fields = Vec::new();
    let Some(first) = find(body, &delimiter, 0) else {
        return Err("the multipart form has no part".to_string());
    };
    let mut at = first + delimiter.len();
    loop {
        if body[at..].starts_with(b"--") {
            return Ok(fields);
        }
        // The rest of the delimiter's line.
        let Some(line) = find(body, b"\r\n", at) else {
            break;
        };
        let start = line + 2;
        let Some(end_of_head) = find(body, b"\r\n\r\n", start) else {
            break;
        };
        let head = String::from_utf8_lossy(&body[start..end_of_head]).into_owned();
        let content = end_of_head + 4;
        let mut next_delimiter = b"\r\n".to_vec();
        next_delimiter.extend_from_slice(&delimiter);
        let Some(end) = find(body, &next_delimiter, content) else {
            break;
        };
        let disposition = head.lines().find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("content-disposition")
                .then(|| value.trim().to_string())
        });
        if let Some(disposition) = disposition {
            if parameter(&disposition, "filename").is_none() {
                if let Some(name) = parameter(&disposition, "name") {
                    let value = String::from_utf8_lossy(&body[content..end]).into_owned();
                    fields.push((name, value));
                }
            }
        }
        at = end + next_delimiter.len();
    }
    Err("the multipart form ends before its closing boundary".to_string())
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|at| at + from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn urlencoded_forms() {
        assert_eq!(
            fields(
                "application/x-www-form-urlencoded; charset=UTF-8",
                b"title=Buy+milk&note=a%26b%3Dc&title=%E2%9C%93&empty=&flag"
            ),
            Ok(pairs(&[
                ("title", "Buy milk"),
                ("note", "a&b=c"),
                ("title", "✓"),
                ("empty", ""),
                ("flag", ""),
            ]))
        );
        assert_eq!(
            fields("application/x-www-form-urlencoded", b""),
            Ok(Vec::new())
        );
        assert!(fields("application/json", b"{}")
            .unwrap_err()
            .starts_with("content-type application/json is not a form"));
    }

    #[test]
    fn multipart_forms() {
        let body = b"--XyZ\r\n\
            Content-Disposition: form-data; name=\"title\"\r\n\r\n\
            Line one\r\nline <two> & \"three\"\r\n\
            --XyZ\r\n\
            Content-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n\
            Content-Type: text/plain\r\n\r\n\
            file body\r\n\
            --XyZ\r\n\
            content-disposition: form-data; name=\"n\"\r\n\r\n\
            7\r\n\
            --XyZ--\r\n";
        assert_eq!(
            fields("multipart/form-data; boundary=\"XyZ\"", body),
            Ok(pairs(&[
                ("title", "Line one\r\nline <two> & \"three\""),
                ("n", "7")
            ]))
        );
        assert_eq!(
            fields("multipart/form-data; boundary=XyZ", &body[..60]),
            Err("the multipart form ends before its closing boundary".to_string())
        );
        assert_eq!(
            fields("multipart/form-data", body),
            Err("the multipart form has no boundary in its content-type".to_string())
        );
    }
}
