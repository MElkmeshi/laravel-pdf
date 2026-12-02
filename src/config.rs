//! The package's settings: the keys of barryvdh/laravel-dompdf's `config/dompdf.php` that apply
//! to the pure-Rust engine.

use std::path::PathBuf;

use laravel::config::Section;

/// The settings of `config/dompdf.php`, with its defaults:
///
/// ```ignore
/// use laravel_pdf::PdfConfig;
///
/// Application::configure()
///     .with_config(|config, _| {
///         let pdf = config.section_mut::<PdfConfig>();
///         pdf.default_paper_size = "letter".to_owned();
///     })
/// ```
#[derive(Debug, Clone, Section)]
pub struct PdfConfig {
    /// The paper size of new documents: `options.default_paper_size`. `a4` by default.
    #[section(default = "a4".to_owned())]
    pub default_paper_size: String,

    /// The orientation of new documents: `options.default_paper_orientation`. `portrait` by
    /// default.
    #[section(default = "portrait".to_owned())]
    pub default_paper_orientation: String,

    /// The directory `load_file` may read from: `options.chroot`. `None` is the application's
    /// base path, as `realpath(base_path())`.
    pub chroot: Option<PathBuf>,

    /// Where relative image paths are found: `public_path`. `None` is the application's
    /// `public` directory.
    pub public_path: Option<PathBuf>,

    /// Cache every PDF that [`render`](crate::Pdf::render) makes: `laravel-pdf.cache.automatic`,
    /// from `LARAVEL_PDF_CACHE_AUTOMATIC`.
    #[env("LARAVEL_PDF_CACHE_AUTOMATIC", default = false)]
    pub cache_automatic: bool,

    /// The cache store: `laravel-pdf.cache.store`, from `LARAVEL_PDF_CACHE_STORE`. The default
    /// store when `None`.
    #[env("LARAVEL_PDF_CACHE_STORE")]
    pub cache_store: Option<String>,

    /// The cache keys' prefix: `laravel-pdf.cache.prefix`. `laravel-pdf`.
    #[section(default = "laravel-pdf".to_owned())]
    pub cache_prefix: String,

    /// How long PDFs are cached, in seconds: `laravel-pdf.cache.ttl`, from
    /// `LARAVEL_PDF_CACHE_TTL`. A day.
    #[env("LARAVEL_PDF_CACHE_TTL", default = 86_400)]
    pub cache_ttl: u64,

    /// The disk `save` writes to when none is given: `dompdf.disk`. `None` writes to the local
    /// filesystem path.
    pub disk: Option<String>,
}

/// The section of the running application, or the defaults outside one.
pub(crate) fn current() -> PdfConfig {
    if laravel::context::Context::current().is_none() {
        return PdfConfig::default();
    }

    laravel::config().get::<PdfConfig>().cloned().unwrap_or_default()
}
