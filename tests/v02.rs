//! 0.2: images, HTML headers and footers, page ranges, scale, metadata, encryption, caching and
//! queued saving.

use base64::Engine;
use laravel::foundation::ApplicationBuilder;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel_pdf::{Meta, Pdf, PdfConfig, PdfServiceProvider, Permission, Unit, dompdf};

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PdfServiceProvider);
        })
        .with_config(|config, _| {
            config.section_mut::<PdfConfig>().public_path =
                Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/public").into());
        })
}

fn create() -> Application {
    configure().create()
}

fn pages(pdf: &[u8]) -> usize {
    lopdf::Document::load_mem(pdf).expect("a PDF").get_pages().len()
}

fn png() -> Vec<u8> {
    std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/public/logo.png")).unwrap()
}

fn long_html() -> String {
    let mut html = String::from("<html><body>");
    for index in 0..120 {
        html.push_str(&format!(
            "<p>Paragraph number {index} with some text to fill the page.</p>"
        ));
    }
    html.push_str("</body></html>");
    html
}

/// An entry of the document information dictionary, as text.
fn info(pdf: &[u8], key: &[u8]) -> String {
    let document = lopdf::Document::load_mem(pdf).unwrap();
    let info = document
        .trailer
        .get(b"Info")
        .and_then(|info| info.as_reference())
        .unwrap();
    let dictionary = document.get_dictionary(info).unwrap();
    let value = dictionary.get(key).unwrap();
    lopdf::decode_text_string(value)
        .unwrap_or_else(|_| String::from_utf8_lossy(value.as_str().unwrap_or_default()).into_owned())
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

#[laravel::test(app = create)]
async fn images_from_data_uris_and_the_public_path_are_drawn(_app: Application) -> laravel::Result<()> {
    let data = base64::engine::general_purpose::STANDARD.encode(png());
    let html = format!(
        "<p>Logo</p><img src=\"data:image/png;base64,{data}\" width=\"20\" height=\"20\"><img src=\"logo.png\" width=\"20\" height=\"20\">"
    );

    let with_images = Pdf::html(html).generate_pdf_content()?;
    let without = Pdf::html("<p>Logo</p>").generate_pdf_content()?;

    assert!(contains(&with_images, b"/Image"), "the images are embedded");
    assert!(!contains(&without, b"/Image"));
    Ok(())
}

#[laravel::test(app = create)]
async fn files_outside_the_chroot_are_not_read(_app: Application) -> laravel::Result<()> {
    let pdf = Pdf::html("<img src=\"/etc/hostname\">").generate_pdf_content()?;
    assert!(!contains(&pdf, b"/Image"));
    Ok(())
}

#[laravel::test(app = create)]
async fn remote_images_are_downloaded_with_the_http_client(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with("cdn.example.com/*", client::response().body(png()));

    let pdf = Pdf::html("<img src=\"https://cdn.example.com/logo.png\" width=\"20\" height=\"20\">")
        .load_remote_images()
        .await?
        .generate_pdf_content()?;

    assert!(contains(&pdf, b"/Image"));
    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test(app = create)]
async fn page_ranges_keep_the_requested_pages(_app: Application) -> laravel::Result<()> {
    let all = Pdf::html(long_html()).generate_pdf_content()?;
    assert!(pages(&all) >= 3, "{} pages", pages(&all));

    let some = Pdf::html(long_html()).page_ranges("1,3").generate_pdf_content()?;
    assert_eq!(pages(&some), 2);
    Ok(())
}

#[laravel::test(app = create)]
async fn html_headers_and_footers_are_drawn_on_every_page(_app: Application) -> laravel::Result<()> {
    let plain = Pdf::html(long_html())
        .margins(20.0, 10.0, 20.0, 10.0, Unit::Millimeter)
        .generate_pdf_content()?;
    let banded = Pdf::html(long_html())
        .margins(20.0, 10.0, 20.0, 10.0, Unit::Millimeter)
        .header_html("<p><b>Acme Inc.</b></p>")
        .footer_html("<p>Page <span class=\"pageNumber\"></span> of <span class=\"totalPages\"></span></p>")
        .generate_pdf_content()?;

    assert_eq!(pages(&plain), pages(&banded));
    let document = lopdf::Document::load_mem(&banded).unwrap();
    let total = pages(&banded);
    let last_page = *document.get_pages().get(&(total as u32)).unwrap();
    let text = document.extract_text(&[total as u32]).unwrap_or_default();
    assert!(
        text.contains(&format!("Page {total} of {total}")),
        "{text:?} on page {last_page:?}"
    );
    assert!(text.contains("Acme Inc."), "{text:?}");
    Ok(())
}

#[laravel::test(app = create)]
async fn scaling_keeps_a_valid_document(_app: Application) -> laravel::Result<()> {
    let pdf = Pdf::html("<p>Small</p>").scale(0.5).generate_pdf_content()?;
    assert_eq!(pages(&pdf), 1);
    let document = lopdf::Document::load_mem(&pdf).unwrap();
    let page = *document.get_pages().get(&1).unwrap();
    let content = String::from_utf8_lossy(&document.get_page_content(page)).into_owned();
    assert!(
        content.contains("0.5 0.0 0.0 0.5 0.0 0.0 cm"),
        "the content is scaled: {}",
        &content[..content.len().min(200)]
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn metadata_is_written(_app: Application) -> laravel::Result<()> {
    let pdf = Pdf::html("<p>x</p>")
        .meta(Meta {
            title: Some("Invoice 7".into()),
            author: Some("Acme".into()),
            ..Meta::default()
        })
        .generate_pdf_content()?;
    assert_eq!(info(&pdf, b"Title"), "Invoice 7");
    assert_eq!(info(&pdf, b"Author"), "Acme");

    let pdf = dompdf::Pdf::load_html("<p>x</p>")
        .add_info([("Title", "Report"), ("Author", "Rivervo")])
        .output()?;
    assert_eq!(info(&pdf, b"Title"), "Report");
    Ok(())
}

#[laravel::test(app = create)]
async fn pdfs_can_be_encrypted(_app: Application) -> laravel::Result<()> {
    let pdf = Pdf::html("<p>Secret</p>")
        .encrypt("user", Some("owner"), Some(&[Permission::Print]))
        .generate_pdf_content()?;
    assert!(contains(&pdf, b"/Encrypt"));
    assert!(!contains(&pdf, b"Secret"), "the content is encrypted");

    let pdf = dompdf::Pdf::load_html("<p>Secret</p>")
        .set_encryption("user", "", &["print", "copy"])
        .output()?;
    assert!(contains(&pdf, b"/Encrypt"));
    Ok(())
}

#[laravel::test(app = create)]
async fn pdfs_can_be_cached(_app: Application) -> laravel::Result<()> {
    let first = Pdf::html("<p>Cached</p>")
        .cache(Some(60), Some("report"))
        .render()
        .await?;
    let cached: Option<String> = laravel::cache::get("laravel-pdf:report").await?;
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(cached.expect("cached"))
            .unwrap(),
        first
    );

    let second = Pdf::html("<p>Cached</p>")
        .cache(Some(60), Some("report"))
        .render()
        .await?;
    assert_eq!(first, second);
    Ok(())
}

#[laravel::test(app = create)]
async fn queued_saves_are_faked(_app: Application) -> laravel::Result<()> {
    let fake = Pdf::fake();

    Pdf::html("<p>Queued</p>")
        .save_queued("reports/1.pdf", None, Some("pdfs"))
        .await?;

    fake.assert_queued(Some("reports/1.pdf"));
    fake.assert_queued(None);
    fake.assert_not_queued(Some("reports/2.pdf"));
    fake.assert_see(&["Queued"]);
    Ok(())
}

#[laravel::test(app = create)]
async fn queued_saves_render_on_the_queue(_app: Application) -> laravel::Result<()> {
    let dir = std::env::temp_dir().join(format!("laravel-pdf-queue-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("queued.pdf");

    Pdf::html("<p>Queued</p>")
        .save_queued(path.to_str().unwrap(), None, None)
        .await?;

    assert!(
        std::fs::read(&path)?.starts_with(b"%PDF-"),
        "the sync queue ran the job"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[laravel::test(app = create)]
async fn pdfs_can_be_mail_attachments(_app: Application) -> laravel::Result<()> {
    let attachment = Pdf::html("<p>x</p>").name("invoice").to_mail_attachment()?;
    assert_eq!(attachment.file_name(), "invoice.pdf");
    assert_eq!(attachment.mime_type(), "application/pdf");
    Ok(())
}
