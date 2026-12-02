//! PDF responses.

use laravel::http::{IntoResponse, Response, StatusCode};

/// A `200` response with the PDF and a `Content-Disposition` of `kind` (`inline` or
/// `attachment`), as Symfony's `HeaderUtils::makeDisposition` writes it, with an ASCII fallback
/// name for non-ASCII file names.
pub(crate) fn pdf_response(pdf: Vec<u8>, kind: &str, filename: &str, content_length: bool) -> Response {
    let mut headers = vec![
        ("content-type", "application/pdf".to_owned()),
        ("content-disposition", disposition(kind, filename)),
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

/// `HeaderUtils::makeDisposition($kind, $filename, $fallback)`.
pub(crate) fn disposition(kind: &str, filename: &str) -> String {
    let cleaned = filename.replace(['"', '\\', '\r', '\n', '/'], "");
    let fallback: String = deunicode::deunicode(&cleaned).replace('%', "");
    if fallback == cleaned {
        return format!("{kind}; filename=\"{cleaned}\"");
    }

    let encoded: String = cleaned
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    format!("{kind}; filename=\"{fallback}\"; filename*=utf-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::disposition;

    #[test]
    fn dispositions_match_symfony() {
        assert_eq!(
            disposition("attachment", "invoice.pdf"),
            "attachment; filename=\"invoice.pdf\""
        );
        assert_eq!(
            disposition("inline", "счёт.pdf"),
            "inline; filename=\"schiot.pdf\"; filename*=utf-8''%D1%81%D1%87%D1%91%D1%82.pdf"
        );
    }
}
