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

use crate::config;
use crate::engine::{self, Document, Encryption, Metadata, Permission};
use crate::fake;
use crate::paper::{Format, Orientation, Unit, oriented};
use crate::response::{pdf_response, quoted_disposition};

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
    images: BTreeMap<String, Vec<u8>>,
    metadata: Metadata,
    encryption: Option<Encryption>,
    page_ranges: Option<String>,
    scale: f32,
    cache: Option<(Option<u64>, Option<String>)>,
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
            images: BTreeMap::new(),
            metadata: Metadata::default(),
            encryption: None,
            page_ranges: None,
            scale: 1.0,
            cache: None,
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

    /// Document information: `meta(title:, author:, subject:, keywords:, creator:, creationDate:)`.
    /// `keywords` is a comma-separated string, as in spatie's.
    #[must_use]
    pub fn meta(mut self, metadata: Meta) -> Self {
        self.metadata = Metadata {
            title: metadata.title,
            author: metadata.author,
            subject: metadata.subject,
            keywords: metadata
                .keywords
                .map(|keywords| {
                    keywords
                        .split(',')
                        .map(|keyword| keyword.trim().to_owned())
                        .filter(|keyword| !keyword.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            creator: metadata.creator,
            producer: None,
            creation_date: metadata.creation_date,
        };
        self
    }

    /// Protects the PDF with passwords: `encrypt($userPassword, $ownerPassword, $permissions)`.
    /// `None` permissions grant every one, as in spatie's.
    #[must_use]
    pub fn encrypt(
        mut self,
        user_password: &str,
        owner_password: Option<&str>,
        permissions: Option<&[Permission]>,
    ) -> Self {
        self.encryption = Some(Encryption {
            user_password: user_password.to_owned(),
            owner_password: owner_password.unwrap_or_default().to_owned(),
            permissions: permissions.map_or_else(
                || {
                    vec![
                        Permission::Print,
                        Permission::Modify,
                        Permission::Copy,
                        Permission::Annotate,
                        Permission::FillForms,
                        Permission::Accessibility,
                        Permission::Assemble,
                        Permission::PrintHighQuality,
                    ]
                },
                <[Permission]>::to_vec,
            ),
        });
        self
    }

    /// Keeps only these pages, such as `1-3,5`: `pageRanges($pageRanges)`.
    #[must_use]
    pub fn page_ranges(mut self, ranges: impl Into<String>) -> Self {
        self.page_ranges = Some(ranges.into());
        self
    }

    /// Scales the content, 1.0 being its size: `scale($scale)`.
    #[must_use]
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Gives the image of an `<img src="...">` its bytes, for images that aren't `data:` URIs
    /// or files under the public path.
    #[must_use]
    pub fn with_image(mut self, src: impl Into<String>, bytes: Vec<u8>) -> Self {
        self.images.insert(src.into(), bytes);
        self
    }

    /// Caches the PDF in the configured cache store, for `ttl` seconds or the configured TTL:
    /// `cache($ttl, $key)`. The key is the SHA-1 of the HTML and options unless given.
    #[must_use]
    pub fn cache(mut self, ttl: Option<u64>, key: Option<&str>) -> Self {
        self.cache = Some((ttl, key.map(str::to_owned)));
        self
    }

    /// Doesn't cache the PDF, even with automatic caching: `dontCache()`.
    #[must_use]
    pub fn dont_cache(mut self) -> Self {
        self.cache = Some((Some(0), None));
        self
    }

    /// Downloads the `http://` and `https://` images of the view, header and footer with the
    /// framework's HTTP client, as Chromium loads them. [`save`](Self::save) does it itself.
    ///
    /// # Errors
    ///
    /// Fails when a view can't be rendered.
    pub async fn load_remote_images(mut self) -> laravel::Result<Self> {
        let mut html = self.get_html()?;
        for band in [&self.header, &self.footer].into_iter().flatten() {
            html.push_str(&render_source(band)?);
        }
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

    /// What the PDF is rendered from.
    fn document(&self) -> laravel::Result<Document> {
        let html = self.get_html()?;
        let header_html = self.header.as_ref().map(render_source).transpose()?;
        let footer_html = self.footer.as_ref().map(render_source).transpose()?;
        let mut sources = engine::image_sources(&html);
        for band in [&header_html, &footer_html].into_iter().flatten() {
            sources.extend(engine::image_sources(band));
        }
        Ok(Document {
            images: crate::dompdf::resolve_images(&sources, &self.images),
            html,
            header_html,
            footer_html,
            size: oriented(self.size, self.orientation),
            margins: self.margins,
            fonts: self.fonts.clone(),
            metadata: self.metadata.clone(),
            encryption: self.encryption.clone(),
            page_ranges: self.page_ranges.clone(),
            scale: self.scale,
        })
    }

    /// The PDF's bytes: `generatePdfContent()`. Caching applies to [`render`](Self::render),
    /// which is async.
    ///
    /// # Errors
    ///
    /// Fails when the view or the PDF can't be rendered.
    pub fn generate_pdf_content(&self) -> laravel::Result<Vec<u8>> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Generated(self.clone(), html)) {
            return Ok(fake::DUMMY_PDF.to_vec());
        }
        Ok(engine::render(&self.document()?)?)
    }

    /// The PDF's bytes, from the cache when [`cache`](Self::cache) or automatic caching is on.
    ///
    /// # Errors
    ///
    /// Fails when the view or the PDF can't be rendered, or the cache fails.
    pub async fn render(&self) -> laravel::Result<Vec<u8>> {
        use base64::Engine;

        let config = config::current();
        let cache = match &self.cache {
            Some((Some(0), _)) => None,
            Some((ttl, key)) => Some((ttl.or(Some(config.cache_ttl)), key.clone())),
            None if config.cache_automatic => Some((Some(config.cache_ttl), None)),
            None => None,
        };
        let Some((ttl, key)) = cache else {
            return self.generate_pdf_content();
        };

        let document = self.document()?;
        let key = format!(
            "{}:{}",
            config.cache_prefix,
            key.unwrap_or_else(|| fingerprint(&document))
        );
        let store = match &config.cache_store {
            Some(name) => laravel::cache::store(name)?,
            None => laravel::cache::store(&laravel::config().section::<laravel::config::cache::Cache>().default)?,
        };
        if let Some(cached) = store.get::<String>(&key).await?
            && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(cached)
        {
            return Ok(bytes);
        }
        let bytes = self.generate_pdf_content()?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let ttl = std::time::Duration::from_secs(ttl.unwrap_or(10 * 365 * 24 * 3600));
        store.put(&key, encoded, ttl).await?;
        Ok(bytes)
    }

    /// The PDF as a mail attachment, named after [`name`](Self::name) (`download.pdf` by
    /// default): `toMailAttachment()`.
    ///
    /// # Errors
    ///
    /// Fails when the view or the PDF can't be rendered.
    pub fn to_mail_attachment(&self) -> laravel::Result<laravel::mail::Attachment> {
        let name = if self.download_name.is_empty() {
            "download.pdf"
        } else {
            &self.download_name
        };
        Ok(laravel::mail::Attachment::from_bytes(self.generate_pdf_content()?, name).content_type("application/pdf"))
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
    /// Remote images are downloaded first.
    ///
    /// # Errors
    ///
    /// Fails when the PDF can't be rendered or written.
    pub async fn save(self, path: &str) -> laravel::Result<Self> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Saved(self.clone(), html, path.to_owned())) {
            return Ok(self);
        }

        let pdf = self.clone().load_remote_images().await?.render().await?;
        write(self.disk.as_deref(), path, pdf).await?;
        Ok(self)
    }

    /// Renders and saves the PDF in a queued job: `saveQueued($path, $connection, $queue)`.
    ///
    /// # Errors
    ///
    /// Fails when the view can't be rendered or the job can't be dispatched.
    pub async fn save_queued(self, path: &str, connection: Option<&str>, queue: Option<&str>) -> laravel::Result<()> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Queued(self.clone(), html, path.to_owned())) {
            return Ok(());
        }
        let this = self.load_remote_images().await?;
        let job = crate::job::GeneratePdf {
            document: this.document()?,
            path: path.to_owned(),
            disk: this.disk.clone(),
        };
        crate::job::dispatch(job, connection, queue).await
    }

    fn respond(self) -> laravel::Result<Response> {
        let html = self.get_html()?;
        if fake::record(fake::Recorded::Responded(self.clone(), html)) {
            return Ok(StatusCode::OK.into_response());
        }

        let pdf = self.generate_pdf_content()?;
        let kind = if self.attachment { "attachment" } else { "inline" };
        Ok(pdf_response(pdf, quoted_disposition(kind, &self.download_name), false))
    }
}

/// Writes the PDF to a disk, or to the local filesystem.
pub(crate) async fn write(disk: Option<&str>, path: &str, pdf: Vec<u8>) -> laravel::Result<()> {
    match disk {
        Some(disk) => laravel::storage::disk(disk)?.put(path, pdf).await?,
        None => std::fs::write(path, pdf)?,
    }
    Ok(())
}

/// The cache key of a document: the SHA-1 of its HTML and options, as spatie's fingerprint.
fn fingerprint(document: &Document) -> String {
    use sha1::{Digest, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(serde_json::to_vec(document).unwrap_or_default());
    hex::encode(hasher.finalize())
}

/// The arguments of spatie's `meta()`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meta {
    /// `title`.
    pub title: Option<String>,
    /// `author`.
    pub author: Option<String>,
    /// `subject`.
    pub subject: Option<String>,
    /// `keywords`, comma-separated.
    pub keywords: Option<String>,
    /// `creator`.
    pub creator: Option<String>,
    /// `creationDate`, as a UNIX timestamp.
    pub creation_date: Option<i64>,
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
