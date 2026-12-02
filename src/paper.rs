//! Paper sizes and orientations.

/// The orientation of the paper: dompdf's `portrait` / `landscape`, spatie's `Orientation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Taller than wide.
    #[default]
    Portrait,
    /// Wider than tall.
    Landscape,
}

impl Orientation {
    /// `landscape` or anything else, which is `portrait`, as dompdf reads it.
    #[must_use]
    pub fn parse(orientation: &str) -> Self {
        if orientation.eq_ignore_ascii_case("landscape") {
            Self::Landscape
        } else {
            Self::Portrait
        }
    }
}

/// The paper formats of spatie/laravel-pdf's `Format` enum. Dompdf's `setPaper` takes the same
/// names as strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// 8.5 × 11 in.
    Letter,
    /// 8.5 × 14 in.
    Legal,
    /// 11 × 17 in.
    Tabloid,
    /// 17 × 11 in.
    Ledger,
    /// 841 × 1189 mm.
    A0,
    /// 594 × 841 mm.
    A1,
    /// 420 × 594 mm.
    A2,
    /// 297 × 420 mm.
    A3,
    /// 210 × 297 mm.
    A4,
    /// 148 × 210 mm.
    A5,
    /// 105 × 148 mm.
    A6,
}

impl Format {
    /// The format's name, as spatie's `Format::value`: `a4`, `letter`...
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Self::Letter => "letter",
            Self::Legal => "legal",
            Self::Tabloid => "tabloid",
            Self::Ledger => "ledger",
            Self::A0 => "a0",
            Self::A1 => "a1",
            Self::A2 => "a2",
            Self::A3 => "a3",
            Self::A4 => "a4",
            Self::A5 => "a5",
            Self::A6 => "a6",
        }
    }

    /// The format named `name`, ignoring case.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Letter,
            Self::Legal,
            Self::Tabloid,
            Self::Ledger,
            Self::A0,
            Self::A1,
            Self::A2,
            Self::A3,
            Self::A4,
            Self::A5,
            Self::A6,
        ]
        .into_iter()
        .find(|format| format.value().eq_ignore_ascii_case(name))
    }

    /// The width and height in millimeters, in portrait.
    #[must_use]
    pub const fn size_mm(self) -> (f32, f32) {
        match self {
            Self::Letter => (215.9, 279.4),
            Self::Legal => (215.9, 355.6),
            Self::Tabloid => (279.4, 431.8),
            Self::Ledger => (431.8, 279.4),
            Self::A0 => (841.0, 1189.0),
            Self::A1 => (594.0, 841.0),
            Self::A2 => (420.0, 594.0),
            Self::A3 => (297.0, 420.0),
            Self::A4 => (210.0, 297.0),
            Self::A5 => (148.0, 210.0),
            Self::A6 => (105.0, 148.0),
        }
    }
}

/// Units for margins and paper sizes: spatie's `Unit` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Unit {
    /// CSS pixels, 96 per inch.
    Pixel,
    /// Inches.
    Inch,
    /// Centimeters.
    Centimeter,
    /// Millimeters.
    #[default]
    Millimeter,
}

impl Unit {
    /// The unit's name, as spatie's `Unit::value`: `px`, `in`, `cm` or `mm`.
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Self::Pixel => "px",
            Self::Inch => "in",
            Self::Centimeter => "cm",
            Self::Millimeter => "mm",
        }
    }

    /// `value` in millimeters.
    #[must_use]
    pub fn to_mm(self, value: f32) -> f32 {
        match self {
            Self::Pixel => value * 25.4 / 96.0,
            Self::Inch => value * 25.4,
            Self::Centimeter => value * 10.0,
            Self::Millimeter => value,
        }
    }
}

/// A page size in millimeters, oriented.
pub(crate) fn oriented((width, height): (f32, f32), orientation: Orientation) -> (f32, f32) {
    let (short, long) = if width <= height {
        (width, height)
    } else {
        (height, width)
    };
    match orientation {
        // Dompdf swaps a portrait size for landscape and keeps a landscape one, as `ledger`.
        Orientation::Landscape if width <= height => (long, short),
        Orientation::Landscape | Orientation::Portrait => (width, height),
    }
}
