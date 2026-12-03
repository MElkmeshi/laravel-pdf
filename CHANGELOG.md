# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

- dompdf's `download` and `stream` quote the file name in `Content-Disposition` only when Symfony's `HeaderUtils::makeDisposition` does: `attachment; filename=invoice.pdf`, not `attachment; filename="invoice.pdf"`.
- A `dejavu` feature that bundles DejaVu Sans regular and bold, the fonts dompdf ships, so `font-family: DejaVu Sans` and non-Latin text work without embedding a font.

## 0.2.0 — 2026-12-02

- Images: `data:` URIs, files under the public path, given bytes (`with_image`) and remote images (`load_remote_images`).
- HTML headers and footers in the page margins, with page numbers.
- Document metadata (`meta`, `add_info`), encryption (`encrypt`, `set_encryption`), `page_ranges` and `scale`.
- Caching (`cache`, `dont_cache`, `render`), queued saving (`save_queued`) with fake assertions, and `to_mail_attachment`.

## 0.1.0 — 2026-12-02

First release.
