//! Renders HTML as a PDF with [printpdf](https://crates.io/crates/printpdf), a pure-Rust HTML and
//! CSS layout engine, the counterpart of dompdf and of Chromium in spatie's Browsershot driver.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use printpdf::{Base64OrRaw, CurTransMat, GeneratePdfOptions, Op, PdfDocument, PdfPage, PdfSaveOptions, Pt};
use serde::{Deserialize, Serialize};

use crate::error::PdfError;

/// Document information, as dompdf's `addInfo` and spatie's `meta()` set it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
    /// `Title`.
    pub title: Option<String>,
    /// `Author`.
    pub author: Option<String>,
    /// `Subject`.
    pub subject: Option<String>,
    /// `Keywords`.
    pub keywords: Vec<String>,
    /// `Creator`.
    pub creator: Option<String>,
    /// `Producer`.
    pub producer: Option<String>,
    /// The creation date, as a UNIX timestamp.
    pub creation_date: Option<i64>,
}

/// What a PDF's users may do, as spatie's `Permission` enum and dompdf's `$pc` list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permission {
    /// Print the document.
    Print,
    /// Change the document.
    Modify,
    /// Copy text and images.
    Copy,
    /// Add or change annotations and fill forms.
    Annotate,
    /// Fill in form fields.
    FillForms,
    /// Extract content for accessibility.
    Accessibility,
    /// Insert, rotate or delete pages.
    Assemble,
    /// Print in high quality.
    PrintHighQuality,
}

impl Permission {
    /// The permission named as dompdf and spatie name them: `print`, `modify`, `copy`, `add`
    /// (annotate)...
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "print" => Self::Print,
            "modify" => Self::Modify,
            "copy" => Self::Copy,
            "add" | "annotate" | "annot-forms" => Self::Annotate,
            "fill-forms" | "fill_forms" => Self::FillForms,
            "extract" | "accessibility" => Self::Accessibility,
            "assemble" => Self::Assemble,
            "print-high" | "print_high_quality" => Self::PrintHighQuality,
            _ => return None,
        })
    }
}

/// Password protection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Encryption {
    /// The password to open the document.
    pub user_password: String,
    /// The password to change its permissions; the user password when empty.
    pub owner_password: String,
    /// What users may do.
    pub permissions: Vec<Permission>,
}

/// Everything a PDF is rendered from. It is serializable, so a queued job can carry it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Document {
    pub html: String,
    /// A header's HTML, with `pageNumber` and `totalPages` filled in for each page.
    pub header_html: Option<String>,
    /// A footer's HTML.
    pub footer_html: Option<String>,
    /// Width and height in millimeters.
    pub size: (f32, f32),
    /// Top, right, bottom and left margins in millimeters.
    pub margins: [f32; 4],
    /// Embedded fonts by family name.
    pub fonts: BTreeMap<String, Vec<u8>>,
    /// The images, by their `src`.
    pub images: BTreeMap<String, Vec<u8>>,
    pub metadata: Metadata,
    pub encryption: Option<Encryption>,
    /// Which pages to keep, as `1-3,5`.
    pub page_ranges: Option<String>,
    /// How much to scale the content, 1.0 being its size.
    pub scale: f32,
}

const MM: f32 = 72.0 / 25.4;

/// The DejaVu Sans faces dompdf ships, under the family names `font-family` selects them by.
#[cfg(feature = "dejavu")]
const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    ("DejaVu Sans", include_bytes!("../fonts/DejaVuSans.ttf")),
    ("DejaVu Sans Bold", include_bytes!("../fonts/DejaVuSans-Bold.ttf")),
];

#[cfg(not(feature = "dejavu"))]
const BUNDLED_FONTS: &[(&str, &[u8])] = &[];

/// Renders the document as a PDF.
pub(crate) fn render(document: &Document) -> Result<Vec<u8>, PdfError> {
    let mut fonts: BTreeMap<String, Base64OrRaw> = document
        .fonts
        .iter()
        .map(|(family, bytes)| (family.clone(), Base64OrRaw::Raw(bytes.clone())))
        .collect();
    for (family, bytes) in BUNDLED_FONTS {
        fonts
            .entry((*family).to_owned())
            .or_insert_with(|| Base64OrRaw::Raw(bytes.to_vec()));
    }
    let images: BTreeMap<String, Base64OrRaw> = document
        .images
        .iter()
        .map(|(src, bytes)| (src.clone(), Base64OrRaw::Raw(bytes.clone())))
        .collect();

    let options = GeneratePdfOptions {
        page_width: Some(document.size.0),
        page_height: Some(document.size.1),
        margin_top: Some(document.margins[0]),
        margin_right: Some(document.margins[1]),
        margin_bottom: Some(document.margins[2]),
        margin_left: Some(document.margins[3]),
        ..Default::default()
    };
    let mut warnings = Vec::new();
    let mut pdf = PdfDocument::from_html(&xhtml(&document.html), &images, &fonts, &options, &mut warnings)
        .map_err(PdfError::Render)?;

    if let Some(ranges) = &document.page_ranges {
        let keep = parse_page_ranges(ranges, pdf.pages.len());
        let pages = std::mem::take(&mut pdf.pages)
            .into_iter()
            .enumerate()
            .filter(|(index, _)| keep.contains(&(index + 1)))
            .map(|(_, page)| page)
            .collect();
        pdf.with_pages(pages);
    }

    if (document.scale - 1.0).abs() > f32::EPSILON && document.scale > 0.0 {
        let height = document.size.1 * MM;
        for page in &mut pdf.pages {
            let mut ops = vec![
                Op::SaveGraphicsState,
                Op::SetTransformationMatrix {
                    matrix: CurTransMat::Translate(Pt(0.0), Pt(height * (1.0 - document.scale))),
                },
                Op::SetTransformationMatrix {
                    matrix: CurTransMat::Scale(document.scale, document.scale),
                },
            ];
            ops.append(&mut page.ops);
            ops.push(Op::RestoreGraphicsState);
            page.ops = ops;
        }
    }

    let total = pdf.pages.len();
    for (slot, html, margin) in [
        (Slot::Header, &document.header_html, document.margins[0]),
        (Slot::Footer, &document.footer_html, document.margins[2]),
    ] {
        let Some(html) = html else { continue };
        if margin <= 0.0 {
            continue;
        }
        for number in 1..=total {
            let filled = fill_page_numbers(html, number, total);
            let band_options = GeneratePdfOptions {
                page_width: Some(document.size.0),
                page_height: Some(margin),
                margin_left: Some(document.margins[3]),
                margin_right: Some(document.margins[1]),
                ..Default::default()
            };
            let band = PdfDocument::from_html(&xhtml(&filled), &images, &fonts, &band_options, &mut warnings)
                .map_err(PdfError::Render)?;
            merge_resources(&mut pdf, &band);
            let Some(band_page) = band.pages.into_iter().next() else {
                continue;
            };
            let offset = match slot {
                Slot::Header => (document.size.1 - margin) * MM,
                Slot::Footer => 0.0,
            };
            overlay(&mut pdf.pages[number - 1], band_page, offset);
        }
    }

    let info = &mut pdf.metadata.info;
    let metadata = &document.metadata;
    if let Some(title) = &metadata.title {
        info.document_title.clone_from(title);
    }
    if let Some(author) = &metadata.author {
        info.author.clone_from(author);
    }
    if let Some(subject) = &metadata.subject {
        info.subject.clone_from(subject);
    }
    if !metadata.keywords.is_empty() {
        info.keywords.clone_from(&metadata.keywords);
    }
    if let Some(creator) = &metadata.creator {
        info.creator.clone_from(creator);
    }
    if let Some(producer) = &metadata.producer {
        info.producer.clone_from(producer);
    }
    if let Some(timestamp) = metadata.creation_date
        && let Ok(date) = printpdf::OffsetDateTime::from_unix_timestamp(timestamp)
    {
        info.creation_date = date;
    }

    let bytes = pdf.save(&PdfSaveOptions::default(), &mut warnings);
    match &document.encryption {
        Some(encryption) => encrypt(&bytes, encryption),
        None => Ok(bytes),
    }
}

#[derive(Clone, Copy)]
enum Slot {
    Header,
    Footer,
}

/// Draws a band (a header or footer page) onto a page, raised by `offset` points.
fn overlay(page: &mut PdfPage, band: PdfPage, offset: f32) {
    page.ops.push(Op::SaveGraphicsState);
    page.ops.push(Op::SetTransformationMatrix {
        matrix: CurTransMat::Translate(Pt(0.0), Pt(offset)),
    });
    page.ops.extend(band.ops);
    page.ops.push(Op::RestoreGraphicsState);
}

/// Adds the fonts, images and graphics states a band uses to the document.
fn merge_resources(pdf: &mut PdfDocument, band: &PdfDocument) {
    for (id, font) in &band.resources.fonts.map {
        pdf.resources
            .fonts
            .map
            .entry(id.clone())
            .or_insert_with(|| font.clone());
    }
    for (id, xobject) in &band.resources.xobjects.map {
        pdf.resources
            .xobjects
            .map
            .entry(id.clone())
            .or_insert_with(|| xobject.clone());
    }
    for (id, state) in &band.resources.extgstates.map {
        pdf.resources
            .extgstates
            .map
            .entry(id.clone())
            .or_insert_with(|| state.clone());
    }
}

/// Fills spatie's (Chromium's) `<span class="pageNumber"></span>` and
/// `<span class="totalPages"></span>`, and dompdf's `{PAGE_NUM}` and `{PAGE_COUNT}`.
pub(crate) fn fill_page_numbers(html: &str, number: usize, total: usize) -> String {
    let mut filled = html
        .replace("{PAGE_NUM}", &number.to_string())
        .replace("{PAGE_COUNT}", &total.to_string());
    for (class, value) in [("pageNumber", number), ("totalPages", total)] {
        for quote in ['"', '\''] {
            let empty = format!("class={quote}{class}{quote}></span>");
            filled = filled.replace(&empty, &format!("class={quote}{class}{quote}>{value}</span>"));
            let closed = format!("class={quote}{class}{quote}/>");
            filled = filled.replace(&closed, &format!("class={quote}{class}{quote}>{value}</span>"));
        }
    }
    filled
}

/// `1-3,5` as the page numbers 1, 2, 3 and 5, out of `total`.
fn parse_page_ranges(ranges: &str, total: usize) -> Vec<usize> {
    let mut pages = Vec::new();
    for part in ranges.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => (start.trim().parse().unwrap_or(1), end.trim().parse().unwrap_or(total)),
            None => match part.parse() {
                Ok(page) => (page, page),
                Err(_) => continue,
            },
        };
        for page in start..=end.min(total) {
            if page >= 1 && !pages.contains(&page) {
                pages.push(page);
            }
        }
    }
    pages
}

/// Encrypts a PDF with RC4 and a 128-bit key (PDF 1.4), as dompdf's CPDF backend does.
fn encrypt(bytes: &[u8], encryption: &Encryption) -> Result<Vec<u8>, PdfError> {
    use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};

    let mut document = lopdf::Document::load_mem(bytes).map_err(|error| PdfError::Render(error.to_string()))?;
    let mut permissions = Permissions::empty();
    for permission in &encryption.permissions {
        permissions |= match permission {
            Permission::Print => Permissions::PRINTABLE,
            Permission::Modify => Permissions::MODIFIABLE,
            Permission::Copy => Permissions::COPYABLE,
            Permission::Annotate => Permissions::ANNOTABLE,
            Permission::FillForms => Permissions::FILLABLE,
            Permission::Accessibility => Permissions::COPYABLE_FOR_ACCESSIBILITY,
            Permission::Assemble => Permissions::ASSEMBLABLE,
            Permission::PrintHighQuality => Permissions::PRINTABLE_IN_HIGH_QUALITY,
        };
    }
    let owner = if encryption.owner_password.is_empty() {
        &encryption.user_password
    } else {
        &encryption.owner_password
    };
    let version = EncryptionVersion::V2 {
        document: &document,
        owner_password: owner,
        user_password: &encryption.user_password,
        key_length: 128,
        permissions,
    };
    let state = EncryptionState::try_from(version).map_err(|error| PdfError::Render(error.to_string()))?;
    document
        .encrypt(&state)
        .map_err(|error| PdfError::Render(error.to_string()))?;
    let mut output = Vec::new();
    document
        .save_to(&mut output)
        .map_err(|error| PdfError::Render(error.to_string()))?;
    Ok(output)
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

/// The `src` of every `<img>`.
pub(crate) fn image_sources(html: &str) -> Vec<String> {
    let mut sources = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(start) = lower[from..].find("<img") {
        let tag_start = from + start;
        let tag_end = lower[tag_start..].find('>').map_or(lower.len(), |end| tag_start + end);
        let tag = &html[tag_start..tag_end];
        let tag_lower = &lower[tag_start..tag_end];
        if let Some(position) = tag_lower.find("src=") {
            let rest = &tag[position + 4..];
            let value = match rest.chars().next() {
                Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or_default(),
                _ => rest
                    .split(|character: char| character.is_whitespace() || character == '/')
                    .next()
                    .unwrap_or_default(),
            };
            let value = value.replace("&amp;", "&");
            if !value.is_empty() && !sources.contains(&value) {
                sources.push(value);
            }
        }
        from = tag_end;
    }
    sources
}

/// The bytes of a `data:` URI.
pub(crate) fn data_uri(src: &str) -> Option<Vec<u8>> {
    let rest = src.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    if meta.ends_with(";base64") {
        base64::engine::general_purpose::STANDARD.decode(data.trim()).ok()
    } else {
        Some(data.as_bytes().to_vec())
    }
}

/// The bytes of a local image, resolved against `base` and kept inside `chroot`, as dompdf
/// refuses files outside it.
pub(crate) fn local_image(src: &str, base: &Path, chroot: &Path) -> Option<Vec<u8>> {
    let path = src.strip_prefix("file://").unwrap_or(src);
    let path = if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        base.join(path.trim_start_matches('/'))
    };
    let resolved = std::fs::canonicalize(path).ok()?;
    let root = std::fs::canonicalize(chroot).unwrap_or_else(|_| chroot.to_path_buf());
    if !resolved.starts_with(&root) {
        return None;
    }
    std::fs::read(resolved).ok()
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
    fn page_numbers_are_filled() {
        assert_eq!(
            fill_page_numbers(
                "<span class=\"pageNumber\"></span> / <span class=\"totalPages\"></span>",
                2,
                5
            ),
            "<span class=\"pageNumber\">2</span> / <span class=\"totalPages\">5</span>"
        );
        assert_eq!(fill_page_numbers("{PAGE_NUM} of {PAGE_COUNT}", 1, 3), "1 of 3");
    }

    #[test]
    fn page_ranges_are_parsed() {
        assert_eq!(parse_page_ranges("1-3,5", 10), vec![1, 2, 3, 5]);
        assert_eq!(parse_page_ranges("2-", 4), vec![2, 3, 4]);
        assert_eq!(parse_page_ranges("9", 3), Vec::<usize>::new());
    }

    #[test]
    fn image_sources_are_found() {
        assert_eq!(
            image_sources("<p><img src=\"a.png\"><IMG alt='x' SRC='data:image/png;base64,AA=='/></p>"),
            vec!["a.png".to_owned(), "data:image/png;base64,AA==".to_owned()]
        );
    }

    #[test]
    fn html_renders_to_a_pdf() {
        let document = Document {
            html: "<h1>Hello</h1>".into(),
            size: (210.0, 297.0),
            scale: 1.0,
            ..Document::default()
        };
        assert!(render(&document).unwrap().starts_with(b"%PDF-"));
    }
}
