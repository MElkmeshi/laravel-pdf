//! The DejaVu Sans fonts dompdf ships, bundled by the `dejavu` feature.

#![cfg(feature = "dejavu")]

use laravel_pdf::dompdf;

fn base_fonts(pdf: &[u8]) -> Vec<String> {
    let document = lopdf::Document::load_mem(pdf).unwrap();
    document
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter_map(|dictionary| dictionary.get(b"BaseFont").ok())
        .filter_map(|name| name.as_name().ok())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect()
}

#[test]
fn dejavu_sans_is_available_without_embedding_it() {
    let pdf = dompdf::Pdf::load_html(
        "<p style=\"font-family: DejaVu Sans\">Привет, Ελλάδα</p><p style=\"font-family: DejaVu Sans; font-weight: bold\">Итого</p>",
    )
    .output()
    .unwrap();

    let fonts = base_fonts(&pdf);
    assert!(fonts.iter().any(|font| font.ends_with("DejaVuSans")), "{fonts:?}");
    assert!(fonts.iter().any(|font| font.ends_with("DejaVuSans-Bold")), "{fonts:?}");
    let text = lopdf::Document::load_mem(&pdf).unwrap().extract_text(&[1]).unwrap();
    assert!(text.contains("Привет"), "{text}");
    assert!(text.contains("Итого"), "{text}");
}

#[test]
fn an_embedded_dejavu_sans_wins_over_the_bundled_one() {
    let bold = include_bytes!("../fonts/DejaVuSans-Bold.ttf").to_vec();
    let pdf = dompdf::Pdf::load_html("<p style=\"font-family: DejaVu Sans\">Hello</p>")
        .with_font("DejaVu Sans", bold)
        .output()
        .unwrap();

    let fonts = base_fonts(&pdf);
    assert!(fonts.iter().any(|font| font.ends_with("DejaVuSans-Bold")), "{fonts:?}");
    assert!(!fonts.iter().any(|font| font.ends_with("DejaVuSans")), "{fonts:?}");
}
