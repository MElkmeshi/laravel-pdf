//! The service provider.

use laravel::config::{Config, Env};
use laravel::foundation::ServiceProvider;

/// Registers the [`PdfConfig`](crate::PdfConfig) section with the defaults of
/// `config/dompdf.php`:
///
/// ```ignore
/// use laravel_pdf::PdfServiceProvider;
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(PdfServiceProvider);
///     })
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct PdfServiceProvider;

impl ServiceProvider for PdfServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }
}
