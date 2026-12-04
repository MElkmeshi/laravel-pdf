//! The dompdf and spatie APIs, ported from both packages' tests where they map.

use laravel::foundation::ApplicationBuilder;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_pdf::{Format, Pdf, PdfServiceProvider, Unit, dompdf};
use serde_json::json;

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PdfServiceProvider);
        })
        .with_views(|views, _| {
            views.namespace("test", "tests/views");
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/dompdf/download", dompdf_download);
                route.get("/dompdf/stream", dompdf_stream);
                route.get("/spatie/inline", spatie_inline);
                route.get("/spatie/download", spatie_download);
            });
        })
}

fn create() -> Application {
    configure().create()
}

async fn dompdf_download() -> laravel::Result<Response> {
    dompdf::Pdf::load_view("test::invoice", json!({ "number": 42, "total": "€10" }))?.download("invoice.pdf")
}

async fn dompdf_stream() -> laravel::Result<Response> {
    dompdf::Pdf::load_html("<p>Hello</p>")
        .set_paper("a4", "landscape")
        .stream("счёт.pdf")
}

async fn spatie_inline() -> Pdf {
    Pdf::view("test::invoice", json!({ "number": 7, "total": "$5" }))
        .format(Format::A4)
        .name("invoice")
}

async fn spatie_download() -> Pdf {
    Pdf::html("<p>Report</p>").download(None)
}

fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

#[laravel::test(app = create)]
async fn dompdf_renders_a_view_to_a_pdf(_app: Application) -> laravel::Result<()> {
    let pdf = dompdf::Pdf::load_view("test::invoice", json!({ "number": 1, "total": "€10" }))?;

    assert!(is_pdf(&pdf.output()?));
    Ok(())
}

#[laravel::test(app = create)]
async fn dompdf_downloads_with_the_php_headers(app: Application) {
    let response = app.get("/dompdf/download").await;

    response
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header("content-disposition", "attachment; filename=invoice.pdf")
        .assert_header_present("content-length");
    assert!(response.text().starts_with("%PDF-"));
}

#[laravel::test(app = create)]
async fn dompdf_streams_inline_with_a_fallback_name(app: Application) {
    app.get("/dompdf/stream").await.assert_ok().assert_header(
        "content-disposition",
        "inline; filename=schiot.pdf; filename*=utf-8''%D1%81%D1%87%D1%91%D1%82.pdf",
    );
}

#[laravel::test(app = create)]
async fn dompdf_saves_to_a_file(_app: Application) -> laravel::Result<()> {
    let dir = std::env::temp_dir().join(format!("laravel-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("saved.pdf");

    dompdf::Pdf::load_html("<p>Saved</p>")
        .save(path.to_str().unwrap())
        .await?;

    assert!(is_pdf(&std::fs::read(&path)?));
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[laravel::test(app = create)]
async fn dompdf_refuses_files_outside_the_chroot(_app: Application) {
    let error = dompdf::Pdf::load_file("/etc/hostname").unwrap_err();

    assert!(error.to_string().contains("Options::chroot"), "{error}");
}

#[laravel::test(app = create)]
async fn dompdf_loads_files_inside_the_chroot(_app: Application) -> laravel::Result<()> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/views/footer.html");

    assert!(is_pdf(&dompdf::Pdf::load_file(path)?.output()?));
    Ok(())
}

#[laravel::test(app = create)]
async fn dompdf_without_html_fails(_app: Application) {
    assert!(dompdf::Pdf::new().output().is_err());
}

#[laravel::test(app = create)]
async fn spatie_responds_inline_by_default(app: Application) {
    let response = app.get("/spatie/inline").await;

    response
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header("content-disposition", "inline; filename=\"invoice.pdf\"");
    assert!(response.text().starts_with("%PDF-"));
}

#[laravel::test(app = create)]
async fn spatie_downloads_as_download_pdf(app: Application) {
    app.get("/spatie/download")
        .await
        .assert_ok()
        .assert_header("content-disposition", "attachment; filename=\"download.pdf\"");
}

#[laravel::test(app = create)]
async fn spatie_renders_headers_footers_margins_and_formats(_app: Application) -> laravel::Result<()> {
    let pdf = Pdf::view("test::invoice", json!({ "number": 3, "total": "1" }))
        .format(Format::A5)
        .landscape()
        .margins(10.0, 10.0, 10.0, 10.0, Unit::Millimeter)
        .header_html("<p>Acme</p>")
        .footer_view("test::footer", json!({ "company": "Acme" }))
        .generate_pdf_content()?;

    assert!(is_pdf(&pdf));
    Ok(())
}

#[laravel::test(app = create)]
async fn spatie_names_get_a_pdf_extension(_app: Application) {
    assert_eq!(Pdf::html("x").name("report").download_name(), "report.pdf");
    assert_eq!(Pdf::html("x").name("report.PDF").download_name(), "report.PDF");
    assert!(Pdf::html("x").download(None).is_download());
    assert!(Pdf::html("x").inline("a").is_inline());
}

#[laravel::test(app = create)]
async fn spatie_base64_encodes_the_pdf(_app: Application) -> laravel::Result<()> {
    use base64::Engine;

    let encoded = Pdf::html("<p>x</p>").base64()?;
    let decoded = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
    assert!(is_pdf(&decoded));
    Ok(())
}

#[laravel::test(app = create)]
async fn the_fake_records_saved_pdfs(_app: Application) -> laravel::Result<()> {
    let fake = Pdf::fake();

    Pdf::view("test::invoice", json!({ "number": 9, "total": "€1" }))
        .save("invoices/9.pdf")
        .await?;

    fake.assert_saved("invoices/9.pdf");
    fake.assert_saved_where(|pdf, path| path.ends_with("9.pdf") && pdf.view_name() == Some("test::invoice"));
    fake.assert_view_is("test::invoice");
    fake.assert_view_has("number", None);
    fake.assert_view_has("number", Some(json!(9)));
    fake.assert_see(&["Invoice 9", "€1"]);
    fake.assert_dont_see(&["Invoice 10"]);
    assert!(!std::path::Path::new("invoices/9.pdf").exists());
    Ok(())
}

#[laravel::test(app = create)]
async fn the_fake_records_responses(app: Application) {
    let fake = Pdf::fake();

    app.get("/spatie/download").await.assert_ok();

    fake.assert_respond_with_pdf(|pdf| pdf.is_download() && pdf.download_name() == "download.pdf");
}

#[laravel::test(app = create)]
#[should_panic(expected = "Did not save a PDF to")]
async fn the_fake_fails_for_unsaved_paths(_app: Application) {
    let fake = Pdf::fake();

    fake.assert_saved("missing.pdf");
}
