//! The package's errors.

/// A PDF couldn't be made.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    /// The HTML couldn't be rendered.
    #[error("The PDF can't be rendered: {0}")]
    Render(String),
    /// No HTML was loaded before rendering.
    #[error("No HTML was loaded: call load_html, load_view or load_file first")]
    NothingLoaded,
    /// A file outside the `chroot` was loaded, as dompdf refuses it.
    #[error("Permission denied on {0}. The file could not be found under the paths specified by Options::chroot.")]
    OutsideChroot(String),
}
