//! PDF responses.

use laravel::http::{IntoResponse, Response, StatusCode};

/// A `200` response with the PDF, its `Content-Disposition` and, when asked, its `Content-Length`.
pub(crate) fn pdf_response(pdf: Vec<u8>, disposition: String, content_length: bool) -> Response {
    let mut headers = vec![
        ("content-type", "application/pdf".to_owned()),
        ("content-disposition", disposition),
    ];
    if content_length {
        headers.push(("content-length", pdf.len().to_string()));
    }

    let mut response = (StatusCode::OK, pdf).into_response();
    for (name, value) in headers {
        if let Ok(value) = value.parse() {
            response.headers_mut().insert(name, value);
        }
    }
    response
}

/// `HeaderUtils::makeDisposition($kind, $filename, $fallback)` with dompdf's fallback,
/// `Str::ascii($filename)` without `%`: the name is quoted only when it isn't an HTTP token,
/// and a non-ASCII name adds a `filename*` parameter.
pub(crate) fn disposition(kind: &str, filename: &str) -> String {
    let cleaned = clean(filename);
    let fallback = ascii_fallback(&cleaned);
    if fallback == cleaned {
        return format!("{kind}; filename={}", quote(&cleaned));
    }

    format!(
        "{kind}; filename={}; filename*=utf-8''{}",
        quote(&fallback),
        rawurlencode(&cleaned)
    )
}

/// spatie's `'inline; filename="'.$name.'"'`, always quoted, with an ASCII fallback and a
/// `filename*` parameter for non-ASCII names, which can't go in a header as they are.
pub(crate) fn quoted_disposition(kind: &str, filename: &str) -> String {
    let cleaned = clean(filename).replace('"', "");
    let fallback = ascii_fallback(&cleaned);
    if fallback == cleaned {
        return format!("{kind}; filename=\"{cleaned}\"");
    }

    format!(
        "{kind}; filename=\"{fallback}\"; filename*=utf-8''{}",
        rawurlencode(&cleaned)
    )
}

fn clean(filename: &str) -> String {
    filename.replace(['\\', '\r', '\n', '/'], "")
}

fn ascii_fallback(filename: &str) -> String {
    deunicode::deunicode(filename).replace('%', "")
}

/// `HeaderUtils::quote($s)`: a token as it is, anything else as a quoted string.
fn quote(value: &str) -> String {
    let is_token = !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*.^_`|~-".contains(&byte));
    if is_token {
        return value.to_owned();
    }

    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// PHP's `rawurlencode`.
fn rawurlencode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{disposition, quoted_disposition};

    #[test]
    fn dispositions_match_symfony() {
        assert_eq!(
            disposition("attachment", "invoice.pdf"),
            "attachment; filename=invoice.pdf"
        );
        assert_eq!(
            disposition("inline", "счёт.pdf"),
            "inline; filename=schiot.pdf; filename*=utf-8''%D1%81%D1%87%D1%91%D1%82.pdf"
        );
        assert_eq!(
            disposition("attachment", "my invoice.pdf"),
            "attachment; filename=\"my invoice.pdf\""
        );
        assert_eq!(
            disposition("attachment", "say \"hi\".pdf"),
            "attachment; filename=\"say \\\"hi\\\".pdf\""
        );
        assert_eq!(
            disposition("inline", "счёт 1.pdf"),
            "inline; filename=\"schiot 1.pdf\"; filename*=utf-8''%D1%81%D1%87%D1%91%D1%82%201.pdf"
        );
    }

    #[test]
    fn spatie_dispositions_are_always_quoted() {
        assert_eq!(
            quoted_disposition("inline", "invoice.pdf"),
            "inline; filename=\"invoice.pdf\""
        );
        assert_eq!(
            quoted_disposition("attachment", "счёт.pdf"),
            "attachment; filename=\"schiot.pdf\"; filename*=utf-8''%D1%81%D1%87%D1%91%D1%82.pdf"
        );
    }
}
