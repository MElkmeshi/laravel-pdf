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
use crate::engine::{self, Document, Encryption, Metadata, Permission};
use crate::error::PdfError;
use crate::paper::{Format, Orientation, oriented};
use crate::response::{disposition, pdf_response};

/// A PDF document: `Barryvdh\DomPDF\PDF`, which the `Pdf` facade returns.
#[derive(Debug, Clone)]
pub struct Pdf {
    html: Option<String>,
    size: (f32, f32),
    orientation: Orientation,
    metadata: Metadata,
    fonts: BTreeMap<String, Vec<u8>>,
    images: BTreeMap<String, Vec<u8>>,
    encryption: Option<Encryption>,
}

impl Default for Pdf {
    fn default() -> Self {
        let config = config::current();
        let size = Format::parse(&config.default_paper_size).map_or((210.0, 297.0), Format::size_mm);
        Self {
            html: None,
            size,
            orientation: Orientation::parse(&config.default_paper_orientation),
            metadata: Metadata::default(),
            fonts: BTreeMap::new(),
            images: BTreeMap::new(),
            encryption: None,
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

    /// Adds document information: `addInfo(['Title' => ..., 'Author' => ...])`, with the keys
    /// `Title`, `Author`, `Subject`, `Keywords` (comma-separated), `Creator` and `Producer`.
    #[must_use]
    pub fn add_info(mut self, info: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        for (key, value) in info {
            let value: String = value.into();
            match key.into().as_str() {
                "Title" => self.metadata.title = Some(value),
                "Author" => self.metadata.author = Some(value),
                "Subject" => self.metadata.subject = Some(value),
                "Keywords" => {
                    self.metadata.keywords = value
                        .split(',')
                        .map(|keyword| keyword.trim().to_owned())
                        .filter(|k| !k.is_empty())
                        .collect();
                }
                "Creator" => self.metadata.creator = Some(value),
                "Producer" => self.metadata.producer = Some(value),
                _ => {}
            }
        }
        self
    }

    /// Protects the PDF with passwords: `setEncryption($password, $ownerpassword, $pc)`, with
    /// dompdf's permission names (`print`, `modify`, `copy`, `add`). An empty list grants none,
    /// as in dompdf.
    #[must_use]
    pub fn set_encryption(mut self, password: &str, owner_password: &str, permissions: &[&str]) -> Self {
        self.encryption = Some(Encryption {
            user_password: password.to_owned(),
            owner_password: owner_password.to_owned(),
            permissions: permissions.iter().filter_map(|name| Permission::parse(name)).collect(),
        });
        self
    }

    /// Gives the image of an `<img src="...">` its bytes, for images that aren't `data:` URIs
    /// or files under the public path.
    #[must_use]
    pub fn with_image(mut self, src: impl Into<String>, bytes: Vec<u8>) -> Self {
        self.images.insert(src.into(), bytes);
        self
    }

    /// Downloads the `http://` and `https://` images with the framework's HTTP client, as dompdf
    /// does with `enable_remote`. Rendering is synchronous, so remote images are fetched here.
    ///
    /// # Errors
    ///
    /// Never fails today; an image that can't be fetched is left out, as dompdf does.
    pub async fn load_remote_images(mut self) -> laravel::Result<Self> {
        let html = self.html.clone().unwrap_or_default();
        for src in engine::image_sources(&html) {
            if self.images.contains_key(&src) || !(src.starts_with("http://") || src.starts_with("https://")) {
                continue;
            }
            if let Ok(response) = laravel::http::client::get(&src).await
                && response.successful()
            {
                self.images.insert(src, response.bytes().to_vec());
            }
        }
        Ok(self)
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
        let html = self.html.clone().ok_or(PdfError::NothingLoaded)?;
        let document = Document {
            images: resolve_images(&engine::image_sources(&html), &self.images),
            html,
            size: oriented(self.size, self.orientation),
            fonts: self.fonts.clone(),
            metadata: self.metadata.clone(),
            encryption: self.encryption.clone(),
            scale: 1.0,
            ..Document::default()
        };
        Ok(engine::render(&document)?)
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
        crate::builder::write(disk, filename, self.output()?).await?;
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
        Ok(pdf_response(pdf, disposition("attachment", filename), true))
    }

    /// A response that shows the PDF in the browser: `stream($filename)`.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered.
    pub fn stream(&self, filename: &str) -> laravel::Result<Response> {
        let pdf = self.output()?;
        Ok(pdf_response(pdf, disposition("inline", filename), false))
    }
}

/// The bytes of each image `src`: the ones given, `data:` URIs, and files under the public
/// path (dompdf's `public_path`, `public/` by default), kept inside the `chroot`.
pub(crate) fn resolve_images(sources: &[String], given: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    let config = config::current();
    let base = base_path();
    let public = config.public_path.clone().unwrap_or_else(|| base.join("public"));
    let chroot = config.chroot.clone().unwrap_or(base);
    let mut images = BTreeMap::new();
    for src in sources {
        let bytes = given.get(src).cloned().or_else(|| engine::data_uri(src)).or_else(|| {
            (!src.starts_with("http://") && !src.starts_with("https://"))
                .then(|| engine::local_image(src, &public, &chroot))
                .flatten()
        });
        if let Some(bytes) = bytes {
            images.insert(src.clone(), bytes);
        }
    }
    images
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
