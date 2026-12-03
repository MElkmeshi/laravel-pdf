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

dompdf ships the DejaVu fonts, so templates can use `font-family: DejaVu Sans` for Cyrillic, Greek, Arabic and other non-Latin text without any setup. To get the same here, turn on the `dejavu` feature, which bundles DejaVu Sans regular and bold (about 1.4 MB) and registers them for every PDF:

```shell
cargo add laravel-pdf --features dejavu
```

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
| `.add_info([("Title", ..), ("Author", ..)])` | `addInfo([...])`: `Title`, `Author`, `Subject`, `Keywords`, `Creator`, `Producer` |
| `.set_encryption(password, owner, &["print", "copy"])` | `setEncryption($password, $owner, $pc)` |
| `.with_image(src, bytes)`, `.load_remote_images().await?` | images dompdf would fetch with `enable_remote` |

`download` and `stream` write `Content-Disposition` as Symfony's `HeaderUtils::makeDisposition` does: the file name is quoted only when it isn't an HTTP token (`attachment; filename=invoice.pdf`, `attachment; filename="my invoice.pdf"`), and a non-ASCII name gets an ASCII fallback and a `filename*` parameter (`inline; filename=schiot.pdf; filename*=utf-8''%D1%81...`). The spatie API always quotes the name, as spatie does.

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
| `.header_view(..)`, `.footer_view(..)`, `.header_html(..)`, `.footer_html(..)` | the same, drawn in the top and bottom margins of every page |
| `.name(name)`, `.download(name)`, `.inline(name)` | the same; `.pdf` is added to names without it |
| `.disk(name)`, `.save(path).await?` | `disk()`, `save()` |
| `.base64()?`, `.generate_pdf_content()?`, `.get_html()?` | `base64()`, `generatePdfContent()`, `getHtml()` |
| `.meta(Meta { title, author, subject, keywords, creator, creation_date })` | `meta(...)` |
| `.encrypt(user, Some(owner), Some(&[Permission::Print]))` | `encrypt($user, $owner, $permissions)`; `None` permissions grant every one |
| `.page_ranges("1-3,5")`, `.scale(0.8)` | `pageRanges()`, `scale()` |
| `.cache(Some(ttl), Some(key))`, `.dont_cache()`, `.render().await?` | `cache()`, `dontCache()`: cached in the configured store |
| `.save_queued(path, connection, queue).await?` | `saveQueued()`: rendered and saved by a queued job |
| `.to_mail_attachment()?` | `toMailAttachment()` |
| `.with_image(src, bytes)`, `.load_remote_images().await?` | images Chromium would fetch |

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

`assert_saved_where`, `assert_dont_see`, `assert_view_has` with a value, `assert_queued` and `assert_not_queued` are there too. The fake belongs to the test's application, so parallel tests don't see each other's PDFs.

## What HTML and CSS the engine supports

printpdf 0.13 lays out HTML and CSS with its own engine, in Rust. It is meant for documents such as invoices, receipts, reports and letters: headings, paragraphs, lists, tables and inline styles for fonts, sizes and colors, flowing over several pages. Fonts you embed with `.with_font("DejaVu Sans", bytes)` are used by `font-family`; with the `dejavu` feature, `DejaVu Sans` (regular and bold) is there without embedding it, and a font you embed under that name wins. Check your templates with it, as support for individual CSS properties is narrower than a browser's.

It doesn't run JavaScript, and it doesn't support everything Chromium (spatie's Browsershot driver) or dompdf does. Keep PDF views simple and table-based, as you would for dompdf. For example:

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

**Images.** `<img src>` may be a `data:` URI, or a file under the public path (`public/` by default, kept inside `chroot` as dompdf does), or any `src` you give bytes to with `with_image`. Remote `http(s)://` images are downloaded with the framework's HTTP client by `load_remote_images().await` and by `save` and `save_queued`; rendering itself is synchronous, so `generate_pdf_content` and responses use the images loaded before.

**Headers and footers** are HTML, rendered in the top and bottom margins of every page, so give the PDF margins for them. As with Chromium, `<span class="pageNumber"></span>` and `<span class="totalPages"></span>` are filled in, and so are dompdf's `{PAGE_NUM}` and `{PAGE_COUNT}`.

## Configuration

The settings are the keys of `config/dompdf.php` that apply to this engine:

| Setting | Default | Meaning |
|---|---|---|
| `default_paper_size` | `a4` | the paper of `dompdf::Pdf` documents |
| `default_paper_orientation` | `portrait` | their orientation |
| `chroot` | the application's base path | where `load_file` may read |
| `disk` | `None` | the disk `dompdf::Pdf::save` writes to (`dompdf.disk`) |
| `public_path` | `public/` | where relative image paths are found (`dompdf.public_path`) |
| `cache_automatic` | `LARAVEL_PDF_CACHE_AUTOMATIC`, `false` | cache every `render` (`laravel-pdf.cache.automatic`) |
| `cache_store` | `LARAVEL_PDF_CACHE_STORE`, the default store | the cache store |
| `cache_prefix` | `laravel-pdf` | the cache keys' prefix |
| `cache_ttl` | `LARAVEL_PDF_CACHE_TTL`, 86400 | seconds PDFs stay cached |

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
- **Encryption** is RC4 with a 128-bit key (PDF 1.4), as dompdf's CPDF backend writes it, for both APIs.
- **Caching** applies to the async `render`, `save` and `save_queued`; `generate_pdf_content` and responses, which are synchronous, render every time.
- **Not possible with this engine:** tagged (accessible) PDFs (`tagged()`) and a document outline built from headings (`documentOutline()`), because printpdf has no structure tree and doesn't report where headings land; `scale()` scales the rendered page rather than re-laying it out as Chromium does.
- **Driver settings** of spatie's package (Browsershot, Cloudflare, Gotenberg, `LARAVEL_PDF_*` variables) don't apply.

## License

PDF for Laravel Rust is open-sourced software licensed under the [MIT license](LICENSE.md). barryvdh/laravel-dompdf is © barryvdh; spatie/laravel-pdf is © Spatie. The DejaVu fonts the `dejavu` feature bundles are © Bitstream and the DejaVu authors, under the [DejaVu fonts license](fonts/DejaVu-LICENSE).
