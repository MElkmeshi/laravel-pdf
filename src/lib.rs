//! PDFs for Laravel Rust with the APIs of
//! [barryvdh/laravel-dompdf](https://github.com/barryvdh/laravel-dompdf) ([`dompdf::Pdf`]) and
//! [spatie/laravel-pdf](https://github.com/spatie/laravel-pdf) ([`Pdf`]), rendered in pure Rust
//! with [printpdf](https://crates.io/crates/printpdf): no Chromium, no PHP.
//!
//! See the [README](https://github.com/rivervo/laravel-pdf) for the guide and the HTML and CSS
//! the engine supports.

mod builder;
mod config;
pub mod dompdf;
mod engine;
mod error;
mod fake;
mod job;
mod paper;
mod provider;
mod response;

pub use crate::builder::{Meta, Pdf};
pub use crate::config::PdfConfig;
pub use crate::engine::{Encryption, Metadata, Permission};
pub use crate::error::PdfError;
pub use crate::fake::PdfFake;
pub use crate::paper::{Format, Orientation, Unit};
pub use crate::provider::PdfServiceProvider;
