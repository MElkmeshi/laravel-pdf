//! Renders HTML as a PDF with [printpdf](https://crates.io/crates/printpdf), a pure-Rust HTML and
//! CSS layout engine, the counterpart of dompdf and of Chromium in spatie's Browsershot driver.

use std::collections::BTreeMap;

use printpdf::{Base64OrRaw, GeneratePdfOptions, PdfDocument, PdfSaveOptions};

use crate::error::PdfError;

/// What a document is rendered with.
#[derive(Debug, Clone, Default)]
pub(crate) struct Layout {
    /// Width and height in millimeters.
    pub size: (f32, f32),
    /// Top, right, bottom and left margins in millimeters.
    pub margins: [f32; 4],
    /// Plain text at the top of every page.
    pub header: Option<String>,
    /// Plain text at the bottom of every page.
    pub footer: Option<String>,
    /// Page numbers at the bottom of every page.
    pub page_numbers: bool,
    /// Embedded fonts by family name.
    pub fonts: BTreeMap<String, Vec<u8>>,
}

/// Renders `html` as a PDF.
pub(crate) fn render(html: &str, layout: &Layout) -> Result<Vec<u8>, PdfError> {
    let options = GeneratePdfOptions {
        page_width: Some(layout.size.0),
        page_height: Some(layout.size.1),
        margin_top: Some(layout.margins[0]),
        margin_right: Some(layout.margins[1]),
        margin_bottom: Some(layout.margins[2]),
        margin_left: Some(layout.margins[3]),
        show_page_numbers: Some(layout.page_numbers),
        header_text: layout.header.clone(),
        footer_text: layout.footer.clone(),
        ..Default::default()
    };
    let fonts: BTreeMap<String, Base64OrRaw> = layout
        .fonts
        .iter()
        .map(|(family, bytes)| (family.clone(), Base64OrRaw::Raw(bytes.clone())))
        .collect();

    let mut warnings = Vec::new();
    let document = PdfDocument::from_html(&xhtml(html), &BTreeMap::new(), &fonts, &options, &mut warnings)
        .map_err(PdfError::Render)?;

    Ok(document.save(&PdfSaveOptions::default(), &mut warnings))
}

/// The HTML as printpdf's parser reads it: without the doctype.
fn xhtml(html: &str) -> String {
    let trimmed = html.trim_start();
    let lower = trimmed.get(..9).map(str::to_ascii_lowercase);
    if lower.as_deref() == Some("<!doctype") {
        return trimmed.split_once('>').map_or("", |(_, rest)| rest).to_owned();
    }
    trimmed.to_owned()
}

/// The text of an HTML fragment, for a header or footer, and whether it asks for page numbers
/// with spatie's `<span class="pageNumber">`.
pub(crate) fn header_text(html: &str) -> (String, bool) {
    let page_numbers = html.contains("pageNumber") || html.contains("totalPages");
    let mut text = String::new();
    let mut in_tag = false;
    for character in html.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(character),
            _ => {}
        }
    }
    let text = text
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    (text.split_whitespace().collect::<Vec<_>>().join(" "), page_numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctypes_are_removed() {
        assert_eq!(xhtml("<!DOCTYPE html>\n<p>a</p>"), "\n<p>a</p>");
        assert_eq!(xhtml("<p>a</p>"), "<p>a</p>");
    }

    #[test]
    fn header_text_keeps_the_text() {
        assert_eq!(
            header_text("<div>Page <span class=\"pageNumber\"></span> &amp; more</div>"),
            ("Page & more".to_owned(), true)
        );
    }

    #[test]
    fn html_renders_to_a_pdf() {
        let pdf = render(
            "<h1>Hello</h1><p>World</p>",
            &Layout {
                size: (210.0, 297.0),
                ..Layout::default()
            },
        )
        .unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
