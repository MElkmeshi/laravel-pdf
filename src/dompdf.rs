//! The API of [barryvdh/laravel-dompdf](https://github.com/barryvdh/laravel-dompdf): load HTML, a
//! view or a file, set the paper, then output, save, download or stream the PDF.
//!
//! ```ignore
//! use laravel_pdf::dompdf::Pdf;
//!
//! pub async fn invoice(Params(id): Params<i64>) -> laravel::Result<Response> {
//!     let invoice = Invoice::find_or_fail(id).await?;
//!
//!     Pdf::load_view("pdf.invoice", data! { invoice })?.download("invoice.pdf")
//! }
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use laravel::http::Response;
use laravel::view::IntoViewData;

use crate::config;
use crate::engine::{self, Layout};
use crate::error::PdfError;
use crate::paper::{Format, Orientation, oriented};
use crate::response::pdf_response;

/// A PDF document: `Barryvdh\DomPDF\PDF`, which the `Pdf` facade returns.
#[derive(Debug, Clone)]
pub struct Pdf {
    html: Option<String>,
    size: (f32, f32),
    orientation: Orientation,
    info: BTreeMap<String, String>,
    fonts: BTreeMap<String, Vec<u8>>,
}

impl Default for Pdf {
    fn default() -> Self {
        let config = config::current();
        let size = Format::parse(&config.default_paper_size).map_or((210.0, 297.0), Format::size_mm);
        Self {
            html: None,
            size,
            orientation: Orientation::parse(&config.default_paper_orientation),
            info: BTreeMap::new(),
            fonts: BTreeMap::new(),
        }
    }
}

impl Pdf {
    /// A document with the configured paper size and orientation.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads HTML: `Pdf::loadHTML($html)`.
    #[must_use]
    pub fn load_html(html: impl Into<String>) -> Self {
        Self::new().html(html)
    }

    /// Renders a view and loads its HTML: `Pdf::loadView($view, $data)`.
    ///
    /// # Errors
    ///
    /// Fails when the view can't be rendered.
    pub fn load_view(view: &str, data: impl IntoViewData) -> laravel::Result<Self> {
        let html = laravel::view::view(view, data).render()?.into_string();
        Ok(Self::load_html(html))
    }

    /// Loads an HTML file: `Pdf::loadFile($file)`. Like dompdf, it reads only files under the
    /// configured `chroot`, the application's base path by default.
    ///
    /// # Errors
    ///
    /// Fails when the file is outside the `chroot` or can't be read.
    pub fn load_file(path: impl AsRef<Path>) -> laravel::Result<Self> {
        let path = path.as_ref();
        let chroot = config::current().chroot.unwrap_or_else(base_path);
        let resolved = std::fs::canonicalize(path).map_err(|_| PdfError::OutsideChroot(path.display().to_string()))?;
        let root = std::fs::canonicalize(&chroot).unwrap_or(chroot);
        if !resolved.starts_with(&root) {
            return Err(PdfError::OutsideChroot(path.display().to_string()).into());
        }

        Ok(Self::load_html(std::fs::read_to_string(&resolved)?))
    }

    fn html(mut self, html: impl Into<String>) -> Self {
        self.html = Some(html.into());
        self
    }

    /// Sets the paper size and orientation: `setPaper('a4', 'landscape')`. Unknown sizes keep
    /// the current one.
    #[must_use]
    pub fn set_paper(mut self, paper: &str, orientation: &str) -> Self {
        if let Some(format) = Format::parse(paper) {
            self.size = format.size_mm();
        }
        self.orientation = Orientation::parse(orientation);
        self
    }

    /// Sets a custom paper size in points, as `setPaper([0, 0, $width, $height])`.
    #[must_use]
    pub fn set_paper_points(mut self, [_, _, width, height]: [f32; 4], orientation: &str) -> Self {
        self.size = (width * 25.4 / 72.0, height * 25.4 / 72.0);
        self.orientation = Orientation::parse(orientation);
        self
    }

    /// Adds document information, such as `Title` or `Author`: `addInfo`. Kept for
    /// compatibility; the 0.1 engine doesn't write it into the file yet.
    #[must_use]
    pub fn add_info(mut self, info: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        self.info
            .extend(info.into_iter().map(|(key, value)| (key.into(), value.into())));
        self
    }

    /// Embeds a font for `font-family: <family>` in the HTML. Dompdf loads fonts from its
    /// `font_dir`; here, pass the TTF or OTF bytes.
    #[must_use]
    pub fn with_font(mut self, family: impl Into<String>, bytes: Vec<u8>) -> Self {
        self.fonts.insert(family.into(), bytes);
        self
    }

    /// The PDF's bytes: `output()`.
    ///
    /// # Errors
    ///
    /// Fails when nothing was loaded or the HTML can't be rendered.
    pub fn output(&self) -> laravel::Result<Vec<u8>> {
        let html = self.html.as_deref().ok_or(PdfError::NothingLoaded)?;
        let layout = Layout {
            size: oriented(self.size, self.orientation),
            fonts: self.fonts.clone(),
            ..Layout::default()
        };
        Ok(engine::render(html, &layout)?)
    }

    /// Writes the PDF to a file, or to the configured `disk`: `save($filename)`.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered or written.
    pub async fn save(&self, filename: &str) -> laravel::Result<&Self> {
        let disk = config::current().disk;
        self.save_to(filename, disk.as_deref()).await
    }

    /// Writes the PDF to a file on a storage disk: `save($filename, $disk)`.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered or written.
    pub async fn save_to(&self, filename: &str, disk: Option<&str>) -> laravel::Result<&Self> {
        let pdf = self.output()?;
        match disk {
            Some(disk) => {
                laravel::storage::disk(disk)?.put(filename, pdf).await?;
            }
            None => std::fs::write(filename, pdf)?,
        }
        Ok(self)
    }

    /// A response that downloads the PDF: `download($filename)`, `document.pdf` by default in
    /// PHP.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered.
    pub fn download(&self, filename: &str) -> laravel::Result<Response> {
        let pdf = self.output()?;
        Ok(pdf_response(pdf, "attachment", filename, true))
    }

    /// A response that shows the PDF in the browser: `stream($filename)`.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered.
    pub fn stream(&self, filename: &str) -> laravel::Result<Response> {
        let pdf = self.output()?;
        Ok(pdf_response(pdf, "inline", filename, false))
    }
}

fn base_path() -> PathBuf {
    if laravel::context::Context::current().is_none() {
        return PathBuf::from(".");
    }
    laravel::config()
        .section::<laravel::config::app::App>()
        .base_path
        .clone()
}
