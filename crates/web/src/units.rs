use serde::{Deserialize, Serialize};
use sqft_engine::item::INCH;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Units {
    #[default]
    Feet,
    Metric,
}

const FOOT: f32 = 12.0 * INCH;

impl Units {
    /// Rooms and walls: `12′ 4″` or `376 cm`.
    pub fn length(self, cm: f32) -> String {
        match self {
            Units::Feet => {
                let inches = (cm / INCH).round() as i32;
                format!("{}′ {}″", inches / 12, inches % 12)
            }
            Units::Metric => format!("{} cm", cm.round()),
        }
    }

    /// Furniture, which shops list in inches.
    pub fn size(self, cm: f32) -> String {
        match self {
            Units::Feet => format!("{}″", tidy(cm / INCH)),
            Units::Metric => format!("{} cm", cm.round()),
        }
    }

    pub fn size_value(self, cm: f32) -> String {
        match self {
            Units::Feet => tidy(cm / INCH),
            Units::Metric => cm.round().to_string(),
        }
    }

    pub fn size_name(self) -> &'static str {
        match self {
            Units::Feet => "in",
            Units::Metric => "cm",
        }
    }

    pub fn area(self, cm2: f32) -> String {
        match self {
            Units::Feet => format!("{} sq ft", (cm2 / FOOT / FOOT).round()),
            Units::Metric => format!("{:.1} m²", cm2 / 1e4),
        }
    }

    pub fn parse_length(self, text: &str) -> Option<f32> {
        parse(text, if self == Units::Feet { FOOT } else { 1.0 })
    }

    pub fn parse_size(self, text: &str) -> Option<f32> {
        parse(text, if self == Units::Feet { INCH } else { 1.0 })
    }
}

fn tidy(v: f32) -> String {
    let half = (v * 2.0).round() / 2.0;
    if half.fract() == 0.0 { format!("{half:.0}") } else { format!("{half:.1}") }
}

/// Reads `12' 4"`, `12 ft 4`, `148 in`, `3.8 m`, `376cm` or a bare number in `bare` centimetres.
fn parse(text: &str, bare: f32) -> Option<f32> {
    let text = text.to_lowercase().replace("''", "\"").replace(',', ".");
    let mut rest = text.as_str();
    let (mut total, mut last) = (0.0, None::<f32>);
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
        let number: f32 = rest[..end].parse().ok()?;
        rest = rest[end..].trim_start();
        let end = rest.find(|c: char| c.is_ascii_digit() || c == '.').unwrap_or(rest.len());
        let unit = match rest[..end].trim() {
            "" => match last {
                Some(u) if u == FOOT => INCH,
                _ => bare,
            },
            "'" | "′" | "’" | "ft" | "foot" | "feet" => FOOT,
            "\"" | "″" | "”" | "in" | "inch" | "inches" => INCH,
            "cm" => 1.0,
            "m" => 100.0,
            "mm" => 0.1,
            _ => return None,
        };
        rest = &rest[end..];
        total += number * unit;
        last = Some(unit);
    }
    (total > 0.0 && total < 20_000.0).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_people_type() {
        let feet = |s| Units::Feet.parse_length(s).map(|v| v.round());
        for s in ["12'4\"", "12 4", "12′ 4″", "12 ft 4 in", "148 in", "376 cm", "3.76m", "12' 4"]
        {
            assert_eq!(feet(s), Some(376.0), "{s}");
        }
        assert_eq!(feet("12"), Some(366.0));
        assert_eq!(Units::Feet.parse_size("84").map(f32::round), Some(213.0));
        assert_eq!(Units::Metric.parse_size("84"), Some(84.0));
        assert_eq!(feet("wide"), None);
        assert_eq!(feet(""), None);
    }

    #[test]
    fn formats_carry_inches() {
        assert_eq!(Units::Feet.length(365.0), "12′ 0″");
        assert_eq!(Units::Feet.size(213.36), "84″");
    }
}
