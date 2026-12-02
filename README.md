# PDF for Laravel Rust

`laravel-pdf` makes PDFs from HTML and views in [Laravel Rust](https://crates.io/crates/laravel-rust) applications. It offers the APIs of both popular Laravel PDF packages, [barryvdh/laravel-dompdf](https://github.com/barryvdh/laravel-dompdf) and [spatie/laravel-pdf](https://github.com/spatie/laravel-pdf), and renders in pure Rust with [printpdf](https://crates.io/crates/printpdf): no Chromium, no Node, no PHP.

> [!NOTE]
> This is a community package maintained by [Rivervo](https://github.com/rivervo). It is not affiliated with barryvdh or Spatie, and it isn't an official package of either. It follows barryvdh/laravel-dompdf **v3.1.2** and spatie/laravel-pdf **2.14.0**: the same method names (in Rust naming), paper formats, response headers and testing assertions. All credit for the APIs goes to their authors.

- [Installation](#installation)
- [The dompdf API](#the-dompdf-api)
- [The spatie API](#the-spatie-api)
- [Testing with the fake](#testing-with-the-fake)
- [What HTML and CSS the engine supports](#what-html-and-css-the-engine-supports)
- [Configuration](#configuration)
- [Differences from PHP](#differences-from-php)
- [Not yet ported (planned for 0.2)](#not-yet-ported-planned-for-02)
- [License](#license)

## Installation

Add the crate to your application:

```shell
cargo add laravel-pdf
```

Register the service provider in `src/app.rs`. It adds the configuration with the defaults of `config/dompdf.php`:

```rust
use laravel_pdf::PdfServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(PdfServiceProvider);
    })
```

There's nothing to migrate and nothing to install on the server.

## The dompdf API

`laravel_pdf::dompdf::Pdf` is barryvdh/laravel-dompdf's `Pdf` facade:

```rust
use laravel_pdf::dompdf::Pdf;

pub async fn invoice(Params(id): Params<i64>) -> laravel::Result<Response> {
    let invoice = Invoice::find_or_fail(id).await?;

    Pdf::load_view("pdf.invoice", data! { invoice })?
        .set_paper("a4", "landscape")
        .download("invoice.pdf")
}
```

| Rust | PHP |
|---|---|
| `Pdf::load_view(view, data)?` | `Pdf::loadView($view, $data)` |
| `Pdf::load_html(html)` | `Pdf::loadHTML($html)` |
| `Pdf::load_file(path)?` | `Pdf::loadFile($path)`, only under `chroot`, the base path by default |
| `.set_paper("a4", "portrait")` | `setPaper('a4', 'portrait')` |
| `.set_paper_points([0.0, 0.0, w, h], "portrait")` | `setPaper([0, 0, $w, $h])`, in points |
| `.output()?` | `output()`: the bytes |
| `.save(path).await?` | `save($path)`, to the configured `disk` when set |
| `.save_to(path, Some("s3")).await?` | `save($path, 's3')` |
| `.download(name)?` | `download($name)`: `Content-Disposition: attachment` and `Content-Length` |
| `.stream(name)?` | `stream($name)`: shown inline in the browser |

Non-ASCII file names get an ASCII fallback and a `filename*` parameter, as Symfony's `HeaderUtils::makeDisposition` writes them.

## The spatie API

`laravel_pdf::Pdf` is spatie/laravel-pdf's `Pdf` facade. Return it from a handler to respond with the PDF:

```rust
use laravel_pdf::{Format, Pdf, Unit};

pub async fn invoice(Params(id): Params<i64>) -> laravel::Result<Pdf> {
    let invoice = Invoice::find_or_fail(id).await?;

    Ok(Pdf::view("pdf.invoice", data! { invoice })
        .format(Format::A4)
        .margins(15.0, 10.0, 15.0, 10.0, Unit::Millimeter)
        .footer_view("pdf.footer", data! { company => "Acme" })
        .name("invoice"))
}
```

The response is inline (shown in the browser) unless you call `.download(None)`, as in spatie's package. To save the PDF instead:

```rust
Pdf::view("pdf.invoice", data! { invoice }).save("invoices/1.pdf").await?;
Pdf::view("pdf.invoice", data! { invoice }).disk("s3").save("invoices/1.pdf").await?;
```

| Rust | PHP |
|---|---|
| `Pdf::view(view, data)`, `Pdf::html(html)` | `Pdf::view()`, `Pdf::html()` |
| `.format(Format::A4)` | `format(Format::A4)`: `letter`, `legal`, `tabloid`, `ledger`, `a0` to `a6` |
| `.paper_size(w, h, Unit::Inch)` | `paperSize($w, $h, $unit)` |
| `.landscape()`, `.portrait()`, `.orientation(..)` | the same |
| `.margins(top, right, bottom, left, unit)` | `margins(...)` |
| `.header_view(..)`, `.footer_view(..)`, `.header_html(..)`, `.footer_html(..)` | the same; see [below](#what-html-and-css-the-engine-supports) |
| `.name(name)`, `.download(name)`, `.inline(name)` | the same; `.pdf` is added to names without it |
| `.disk(name)`, `.save(path).await?` | `disk()`, `save()` |
| `.base64()?`, `.generate_pdf_content()?`, `.get_html()?` | `base64()`, `generatePdfContent()`, `getHtml()` |

As in spatie's package, the format is `letter` until you set one.

## Testing with the fake

`Pdf::fake()` is spatie's fake: while it lives, nothing is rendered or written, and saved, generated and returned PDFs are recorded for its assertions:

```rust
use laravel_pdf::Pdf;

#[laravel::test]
async fn invoices_are_saved(app: Application) -> laravel::Result<()> {
    let pdf = Pdf::fake();

    app.post("/invoices/1/archive").await.assert_ok();

    pdf.assert_saved("invoices/1.pdf");
    pdf.assert_view_is("pdf.invoice");
    pdf.assert_view_has("invoice", None);
    pdf.assert_see(&["Invoice #1"]);
    pdf.assert_respond_with_pdf(|pdf| pdf.is_download());
    Ok(())
}
```

`assert_saved_where`, `assert_dont_see` and `assert_view_has` with a value are there too. The fake belongs to the test's application, so parallel tests don't see each other's PDFs.

## What HTML and CSS the engine supports

printpdf 0.13 lays out HTML and CSS with its own engine, in Rust. It is meant for documents such as invoices, receipts, reports and letters: headings, paragraphs, lists, tables and inline styles for fonts, sizes and colors, flowing over several pages. Fonts you embed with `.with_font("DejaVu Sans", bytes)` are used by `font-family`. Check your templates with it, as support for individual CSS properties is narrower than a browser's.

It doesn't run JavaScript, and it doesn't support everything Chromium (spatie's Browsershot driver) or dompdf does: no remote resources and no images in 0.1. Keep PDF views simple and table-based, as you would for dompdf. For example:

```html
<!DOCTYPE html>
<html>
<body style="font-family: sans-serif; font-size: 12px">
  <h1 style="color: #111">Invoice {{ invoice.number }}</h1>
  <table style="width: 100%; border-collapse: collapse">
    {% for line in invoice.lines %}
    <tr><td>{{ line.description }}</td><td style="text-align: right">{{ line.total }}</td></tr>
    {% endfor %}
  </table>
</body>
</html>
```

**Headers and footers are plain text.** printpdf writes a line of text at the top and bottom of each page, so the HTML of `header_view` and `footer_view` is reduced to its text. A footer containing spatie's `<span class="pageNumber"></span>` (or `totalPages`) turns on page numbers.

## Configuration

The settings are the keys of `config/dompdf.php` that apply to this engine:

| Setting | Default | Meaning |
|---|---|---|
| `default_paper_size` | `a4` | the paper of `dompdf::Pdf` documents |
| `default_paper_orientation` | `portrait` | their orientation |
| `chroot` | the application's base path | where `load_file` may read |
| `disk` | `None` | the disk `dompdf::Pdf::save` writes to (`dompdf.disk`) |

Change them in your application's `with_config` callback:

```rust
use laravel_pdf::PdfConfig;

Application::configure()
    .with_config(|config, _| {
        config.section_mut::<PdfConfig>().default_paper_size = "letter".to_owned();
    })
```

## Differences from PHP

- **One engine for both APIs.** dompdf and Browsershot (Chromium) are replaced by printpdf, so layouts can differ from what either renders; see [What HTML and CSS the engine supports](#what-html-and-css-the-engine-supports).
- **Both facades are named `Pdf`**: `laravel_pdf::dompdf::Pdf` for dompdf's and `laravel_pdf::Pdf` for spatie's.
- **dompdf's engine options** (`font_dir`, `dpi`, `enable_php`, `enable_javascript`, `enable_remote`, `pdf_backend` and the others) don't apply to printpdf and aren't read. `set_option` and `set_options` aren't offered for the same reason.
- **Driver settings** of spatie's package (Browsershot, Cloudflare, Gotenberg, `LARAVEL_PDF_*` variables) don't apply.

## Not yet ported (planned for 0.2)

- **Images** (`<img>`, data URIs and files) and **remote resources**.
- **HTML headers and footers**; they are text in 0.1.
- **Document metadata** (`add_info`, spatie's `meta`) written into the file, and **encryption** (`setEncryption`, `encrypt`).
- **Queued saving** (`saveQueued`), **caching**, `scale`, `pageRanges`, `tagged`, `documentOutline`, and mail attachments (`toMailAttachment`).

## License

PDF for Laravel Rust is open-sourced software licensed under the [MIT license](LICENSE.md). barryvdh/laravel-dompdf is © barryvdh; spatie/laravel-pdf is © Spatie.
