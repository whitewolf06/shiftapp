//! One complete HTTP/1.1 response from the local Docker pipe.
const LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn parse(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    response(raw).ok_or_else(|| "Не удалось прочитать ответ Docker Desktop.".into())
}

fn response(mut input: &[u8]) -> Option<(u16, Vec<u8>)> {
    if input.len() > LIMIT {
        return None;
    }
    let status = line(&mut input)?.strip_prefix(b"HTTP/1.1 ")?;
    let code = status.get(..3)?;
    if !code.iter().all(u8::is_ascii_digit) || status.get(3) != Some(&b' ') {
        return None;
    }
    let code = std::str::from_utf8(code).ok()?.parse::<u16>().ok()?;
    if !(200..=599).contains(&code) {
        return None;
    }

    let mut length = None;
    let mut chunked = false;
    let mut close = false;
    let mut keep_alive = false;
    loop {
        let bytes = line(&mut input)?;
        if bytes.is_empty() {
            break;
        }
        let (key, value) = field(bytes)?;
        if key.eq_ignore_ascii_case(b"Content-Length") {
            if length.is_some() || chunked || !value.iter().all(u8::is_ascii_digit) {
                return None;
            }
            length = Some(std::str::from_utf8(value).ok()?.parse::<usize>().ok()?);
        } else if key.eq_ignore_ascii_case(b"Transfer-Encoding") {
            if chunked || length.is_some() || !value.eq_ignore_ascii_case(b"chunked") {
                return None;
            }
            chunked = true;
        } else if key.eq_ignore_ascii_case(b"Connection") {
            for part in value.split(|&b| b == b',') {
                let name = part.trim_ascii();
                if !token(name)?.is_empty() {
                    return None;
                }
                close |= name.eq_ignore_ascii_case(b"close");
                keep_alive |= name.eq_ignore_ascii_case(b"keep-alive");
            }
        }
    }
    if close && keep_alive {
        return None;
    }
    let body = if matches!(code, 204 | 304) {
        if chunked || !input.is_empty() || length.is_some_and(|n| n != 0) {
            return None;
        }
        Vec::new()
    } else if chunked {
        chunks(input)?
    } else if length.map_or(close, |n| n == input.len()) {
        input.to_vec()
    } else {
        return None;
    };
    Some((code, body))
}

fn line<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let end = input.iter().position(|&b| b == b'\r')?;
    let (bytes, rest) = input.split_at(end);
    *input = rest.strip_prefix(b"\r\n")?;
    if bytes.iter().any(|&b| b.is_ascii_control() && b != b'\t') {
        return None;
    }
    Some(bytes)
}

// Consume one RFC token, returning the remainder of the field.
fn token(bytes: &[u8]) -> Option<&[u8]> {
    let n = bytes
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        .count();
    (n > 0).then_some(&bytes[n..])
}

fn field(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let rest = token(bytes)?;
    let name = &bytes[..bytes.len() - rest.len()];
    Some((name, rest.strip_prefix(b":")?.trim_ascii()))
}

fn extension_value(bytes: &[u8]) -> Option<&[u8]> {
    let Some(mut rest) = bytes.strip_prefix(b"\"") else {
        return token(bytes);
    };
    while let Some((&b, after)) = rest.split_first() {
        match b {
            b'"' => return Some(after),
            b'\\' => rest = after.get(1..)?,
            _ => rest = after,
        }
    }
    None
}

fn chunk_size(bytes: &[u8]) -> Option<usize> {
    let n = bytes.iter().take_while(|b| b.is_ascii_hexdigit()).count();
    let (digits, mut rest) = bytes.split_at(n);
    let size = usize::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
    while !rest.is_empty() {
        let extension = rest
            .trim_ascii_start()
            .strip_prefix(b";")?
            .trim_ascii_start();
        rest = token(extension)?;
        if let Some(value) = rest.trim_ascii_start().strip_prefix(b"=") {
            rest = extension_value(value.trim_ascii_start())?;
        }
    }
    Some(size)
}

fn chunks(mut input: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let size = chunk_size(line(&mut input)?)?;
        if size == 0 {
            break;
        }
        body.extend_from_slice(input.get(..size)?);
        input = input[size..].strip_prefix(b"\r\n")?;
    }
    loop {
        let bytes = line(&mut input)?;
        if bytes.is_empty() {
            return input.is_empty().then_some(body);
        }
        let (key, _) = field(bytes)?;
        if key.eq_ignore_ascii_case(b"Content-Length")
            || key.eq_ignore_ascii_case(b"Transfer-Encoding")
            || key.eq_ignore_ascii_case(b"Connection")
        {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodyless_success_and_length_delimited_error() {
        assert_eq!(
            parse(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap(),
            (204, vec![])
        );
        let raw = b"HTTP/1.1 404 Not Found\r\ncoNTent-LENGTH:\t7\r\n\r\nmissing";
        assert_eq!(parse(raw).unwrap(), (404, b"missing".to_vec()));
        assert!(parse(b"HTTP/1.1 204 OK\r\nContent-Length: 1\r\n\r\nx").is_err());
    }

    #[test]
    fn close_delimited_only_if_explicit() {
        let raw = b"HTTP/1.1 409 Conflict\r\nconnection: Close\r\n\r\nx\r\ny\x00";
        assert_eq!(parse(raw).unwrap(), (409, b"x\r\ny\x00".to_vec()));
        assert!(parse(b"HTTP/1.1 200 OK\r\n\r\nx").is_err());
    }

    #[test]
    fn chunk_extensions_and_trailers() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: Chunked\r\n\r\n\
                    2;extra;meta=\"a;b\"\r\n[]\r\n1;tag=a\r\n\n\r\n0\r\nTrailer-Name: done\r\n\r\n";
        assert_eq!(parse(raw).unwrap(), (200, b"[]\n".to_vec()));
        for end in 0..raw.len() {
            assert!(parse(&raw[..end]).is_err());
        }
    }

    #[test]
    fn malformed_or_conflicting_headers_are_rejected() {
        for headers in [
            "Content-Length: 1\r\nContent-Length: 2",
            "Content-Length: 3",
            "Content-Length: 0",
            "Content-Length: +1",
            "Content-Length : 1",
            "Transfer-Encoding: chunked\r\nContent-Length: 1",
            "Content-Length: 1\r\nTransfer-Encoding: chunked",
            "Connection: keep-alive, close",
            "Connection: close\nHidden: x",
            "Connection: close\r\n bad",
            "Transfer-Encoding: gzip",
        ] {
            let raw = format!("HTTP/1.1 200 OK\r\n{headers}\r\n\r\nx");
            assert!(parse(raw.as_bytes()).is_err());
        }
        assert!(parse(b"HTTP/1.1 20 OK\r\nContent-Length: 0\r\n\r\n").is_err());
    }

    #[test]
    fn malformed_chunks_and_oversize_bodies_are_rejected() {
        for body in [
            "0\r\n\r\nextra",
            "0\r\nContent-Length: 1\r\n\r\n",
            "1;key=\"bad\r\nx\r\n0\r\n\r\n",
            "Z\r\n",
            "FFFFFFFFFFFFFFFF\r\n",
            "1\r\nxy\r\n0\r\n\r\n",
            "0\r\nBad trailer\r\n\r\n",
        ] {
            let raw = format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{body}");
            assert!(parse(raw.as_bytes()).is_err());
        }
        let mut raw = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
        raw.resize(LIMIT + 1, b'x');
        assert!(parse(&raw).is_err());
    }
}
