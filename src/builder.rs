//! The API of [spatie/laravel-pdf](https://github.com/spatie/laravel-pdf): build a PDF from a view
//! or HTML, then save it or return it as a response.
//!
//! ```ignore
//! use laravel_pdf::{Format, Pdf};
//!
//! pub async fn invoice(Params(id): Params<i64>) -> laravel::Result<Pdf> {
//!     let invoice = Invoice::find_or_fail(id).await?;
//!
//!     Ok(Pdf::view("pdf.invoice", data! { invoice }).format(Format::A4).name("invoice.pdf"))
//! }
//! ```

use std::collections::BTreeMap;

use laravel::http::{IntoResponse, Response, StatusCode};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::engine::{self, Layout};
use crate::fake;
use crate::paper::{Format, Orientation, Unit, oriented};
use crate::response::pdf_response;

#[derive(Debug, Clone, PartialEq)]
enum Source {
    View(String, Map<String, Value>),
    Html(String),
}

/// A PDF being built: `Spatie\LaravelPdf\PdfBuilder`, which the `Pdf` facade returns.
///
/// Return it from a handler to respond with the PDF, inline unless you called
/// [`download`](Self::download).
#[derive(Debug, Clone, PartialEq)]
pub struct Pdf {
    source: Source,
    header: Option<Source>,
    footer: Option<Source>,
    size: (f32, f32),
    orientation: Orientation,
    margins: [f32; 4],
    download_name: String,
    attachment: bool,
    disk: Option<String>,
    fonts: BTreeMap<String, Vec<u8>>,
}

fn view_data(data: impl Serialize) -> Map<String, Value> {
    match serde_json::to_value(data) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

impl Pdf {
    fn from_source(source: Source) -> Self {
        Self {
            source,
            header: None,
            footer: None,
            size: Format::Letter.size_mm(),
            orientation: Orientation::Portrait,
            margins: [0.0; 4],
            download_name: String::new(),
            attachment: false,
            disk: None,
            fonts: BTreeMap::new(),
        }
    }

    /// A PDF of a view: `Pdf::view($view, $data)`. The format is `letter` until you set one, as
    /// Chromium's default in spatie's package.
    #[must_use]
    pub fn view(view: impl Into<String>, data: impl Serialize) -> Self {
        Self::from_source(Source::View(view.into(), view_data(data)))
    }

    /// A PDF of HTML: `Pdf::html($html)`.
    #[must_use]
    pub fn html(html: impl Into<String>) -> Self {
        Self::from_source(Source::Html(html.into()))
    }

    /// A header from a view, on every page: `headerView`. See the README on what headers can
    /// hold.
    #[must_use]
    pub fn header_view(mut self, view: impl Into<String>, data: impl Serialize) -> Self {
        self.header = Some(Source::View(view.into(), view_data(data)));
        self
    }

    /// A footer from a view, on every page: `footerView`.
    #[must_use]
    pub fn footer_view(mut self, view: impl Into<String>, data: impl Serialize) -> Self {
        self.footer = Some(Source::View(view.into(), view_data(data)));
        self
    }

    /// A header from HTML: `headerHtml`.
    #[must_use]
    pub fn header_html(mut self, html: impl Into<String>) -> Self {
        self.header = Some(Source::Html(html.into()));
        self
    }

    /// A footer from HTML: `footerHtml`.
    #[must_use]
    pub fn footer_html(mut self, html: impl Into<String>) -> Self {
        self.footer = Some(Source::Html(html.into()));
        self
    }

    /// The paper format: `format(Format::A4)`.
    #[must_use]
    pub fn format(mut self, format: Format) -> Self {
        self.size = format.size_mm();
        self
    }

    /// A custom paper size: `paperSize($width, $height, $unit)`.
    #[must_use]
    pub fn paper_size(mut self, width: f32, height: f32, unit: Unit) -> Self {
        self.size = (unit.to_mm(width), unit.to_mm(height));
        self
    }

    /// Landscape orientation: `landscape()`.
    #[must_use]
    pub fn landscape(self) -> Self {
        self.orientation(Orientation::Landscape)
    }

    /// Portrait orientation: `portrait()`.
    #[must_use]
    pub fn portrait(self) -> Self {
        self.orientation(Orientation::Portrait)
    }

    /// The orientation: `orientation(Orientation::Landscape)`.
    #[must_use]
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The margins: `margins($top, $right, $bottom, $left, $unit)`.
    #[must_use]
    pub fn margins(mut self, top: f32, right: f32, bottom: f32, left: f32, unit: Unit) -> Self {
        self.margins = [top, right, bottom, left].map(|margin| unit.to_mm(margin));
        self
    }

    /// The file name of the response, with `.pdf` added when missing: `name($downloadName)`.
    #[must_use]
    pub fn name(mut self, download_name: &str) -> Self {
        let mut name = download_name.to_owned();
        if !name.to_ascii_lowercase().ends_with(".pdf") {
            name.push_str(".pdf");
        }
        self.download_name = name;
        self
    }

    /// Responds with a download: `download($downloadName)`, `download.pdf` when no name is set.
    #[must_use]
    pub fn download(mut self, download_name: Option<&str>) -> Self {
        if self.download_name.is_empty() {
            self = self.name(download_name.unwrap_or("download"));
        }
        self.attachment = true;
        self
    }

    /// Responds inline, shown in the browser: `inline($downloadName)`.
    #[must_use]
    pub fn inline(mut self, download_name: &str) -> Self {
        self = self.name(download_name);
        self.attachment = false;
        self
    }

    /// Saves to a storage disk instead of a local path: `disk($diskName)`.
    #[must_use]
    pub fn disk(mut self, disk: impl Into<String>) -> Self {
        self.disk = Some(disk.into());
        self
    }

    /// Embeds a font for `font-family: <family>` in the HTML, as TTF or OTF bytes.
    #[must_use]
    pub fn with_font(mut self, family: impl Into<String>, bytes: Vec<u8>) -> Self {
        self.fonts.insert(family.into(), bytes);
        self
    }

    /// The view's name, when the PDF is made from a view.
    #[must_use]
    pub fn view_name(&self) -> Option<&str> {
        match &self.source {
            Source::View(name, _) => Some(name),
            Source::Html(_) => None,
        }
    }

    /// The view's data, empty for HTML.
    #[must_use]
    pub fn view_data(&self) -> Map<String, Value> {
        match &self.source {
            Source::View(_, data) => data.clone(),
            Source::Html(_) => Map::new(),
        }
    }

    /// The response's file name.
    #[must_use]
    pub fn download_name(&self) -> &str {
        &self.download_name
    }

    /// Whether the response is a download: `isDownload()`.
    #[must_use]
    pub fn is_download(&self) -> bool {
        self.attachment
    }

    /// Whether the response is shown inline: `isInline()`.
    #[must_use]
    pub fn is_inline(&self) -> bool {
        !self.attachment
    }

    /// The document's HTML, rendering the view: `getHtml()`.
    ///
    /// # Errors
    ///
    /// Fails when the view can't be rendered.
    pub fn get_html(&self) -> laravel::Result<String> {
        render_source(&self.source)
    }

    /// The PDF's bytes: `generatePdfContent()`.
    ///
    /// # Errors
    ///
    /// Fails when the view or the PDF can't be rendered.
    pub fn generate_pdf_content(&self) -> laravel::Result<Vec<u8>> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Generated(self.clone(), html.clone())) {
            return Ok(fake::DUMMY_PDF.to_vec());
        }

        let mut layout = Layout {
            size: oriented(self.size, self.orientation),
            margins: self.margins,
            fonts: self.fonts.clone(),
            ..Layout::default()
        };
        if let Some(header) = &self.header {
            let (text, numbers) = engine::header_text(&render_source(header)?);
            layout.header = Some(text).filter(|text| !text.is_empty());
            layout.page_numbers |= numbers;
        }
        if let Some(footer) = &self.footer {
            let (text, numbers) = engine::header_text(&render_source(footer)?);
            layout.footer = Some(text).filter(|text| !text.is_empty());
            layout.page_numbers |= numbers;
        }

        Ok(engine::render(&html, &layout)?)
    }

    /// The PDF as base64: `base64()`.
    ///
    /// # Errors
    ///
    /// Fails when the view or the PDF can't be rendered.
    pub fn base64(&self) -> laravel::Result<String> {
        use base64::Engine;
        Ok(base64::engine::general_purpose::STANDARD.encode(self.generate_pdf_content()?))
    }

    /// Saves the PDF to `path`, on the [`disk`](Self::disk) when one is set: `save($path)`.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered or written.
    pub async fn save(self, path: &str) -> laravel::Result<Self> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Saved(self.clone(), html, path.to_owned())) {
            return Ok(self);
        }

        let pdf = self.generate_pdf_content()?;
        match &self.disk {
            Some(disk) => {
                laravel::storage::disk(disk)?.put(path, pdf).await?;
            }
            None => std::fs::write(path, pdf)?,
        }
        Ok(self)
    }

    fn respond(self) -> laravel::Result<Response> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Responded(self.clone(), html)) {
            return Ok(StatusCode::OK.into_response());
        }

        let pdf = self.generate_pdf_content()?;
        let kind = if self.attachment { "attachment" } else { "inline" };
        Ok(pdf_response(pdf, kind, &self.download_name, false))
    }
}

impl IntoResponse for Pdf {
    fn into_response(self) -> Response {
        self.respond().into_response()
    }
}

fn render_source(source: &Source) -> laravel::Result<String> {
    match source {
        Source::Html(html) => Ok(html.clone()),
        Source::View(name, data) => Ok(laravel::view::view(name.as_str(), data.clone()).render()?.into_string()),
    }
}
