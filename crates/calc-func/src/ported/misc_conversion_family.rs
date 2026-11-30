use crate::ported::excel_numeric::crt_log10;
use crate::ported::excel_numeric::crt_pow;
use crate::ported::excel_numeric::{excel_x87_div, excel_x87_mul};
use crate::value::ExcelText;
use crate::value::WorksheetErrorCode;

const THAI_DIGITS: [&str; 10] = [
    "ศูนย์",
    "หนึ่ง",
    "สอง",
    "สาม",
    "สี่",
    "ห้า",
    "หก",
    "เจ็ด",
    "แปด",
    "เก้า",
];
const THAI_PLACES: [&str; 6] = ["", "สิบ", "ร้อย", "พัน", "หมื่น", "แสน"];

fn render_thai_under_million(mut value: u32, has_higher_digits: bool) -> String {
    if value == 0 {
        return String::new();
    }
    let mut digits = [0_u32; 6];
    for idx in 0..6 {
        digits[idx] = value % 10;
        value /= 10;
    }
    let mut out = String::new();
    for pos in (0..6).rev() {
        let digit = digits[pos];
        if digit == 0 {
            continue;
        }
        match pos {
            1 if digit == 1 => out.push_str("สิบ"),
            1 if digit == 2 => out.push_str("ยี่สิบ"),
            1 => {
                out.push_str(THAI_DIGITS[digit as usize]);
                out.push_str("สิบ");
            }
            // "เอ็ด" for a final 1 after any higher digit, including a higher million group:
            // 1,000,001 is "หนึ่งล้านเอ็ด" (live Excel 20430, W111-5 G8-07).
            0 if digit == 1 && (has_higher_digits || digits[1..].iter().any(|d| *d != 0)) => {
                out.push_str("เอ็ด")
            }
            0 => out.push_str(THAI_DIGITS[digit as usize]),
            _ => {
                out.push_str(THAI_DIGITS[digit as usize]);
                out.push_str(THAI_PLACES[pos]);
            }
        }
    }
    out
}

fn render_thai_integer(mut value: u128) -> String {
    if value == 0 {
        return "ศูนย์".to_string();
    }
    let mut groups = Vec::new();
    while value > 0 {
        groups.push((value % 1_000_000) as u32);
        value /= 1_000_000;
    }
    let mut out = String::new();
    for (idx, group) in groups.iter().enumerate().rev() {
        if *group == 0 {
            continue;
        }
        let has_higher_groups = groups[idx + 1..].iter().any(|g| *g != 0);
        out.push_str(&render_thai_under_million(*group, has_higher_groups));
        for _ in 0..idx {
            out.push_str("ล้าน");
        }
    }
    out
}

/// The amount in satang (hundredths): the value is first rounded to 15 significant digits,
/// then to two decimals half away from zero in decimal, so 1.005 is 1 baht 1 satang, 0.995 is
/// one baht, and 9,999,999,999,999,998 reads as 10^16 (live Excel 20430, W111-5 G8-07).
fn bahttext_satang(magnitude: f64) -> u128 {
    if magnitude == 0.0 {
        return 0;
    }
    // 15 significant digits: d.dddddddddddddd e X
    let text = format!("{magnitude:.14e}");
    let (mantissa, exponent) = text.split_once('e').expect("exponent form");
    let digits: u128 = mantissa.replace('.', "").parse().expect("15 digits");
    let exponent: i32 = exponent.parse().expect("exponent");
    // value = digits * 10^(exponent - 14); satang = value * 100 = digits * 10^(exponent - 12)
    let shift = exponent - 12;
    if shift >= 0 {
        return digits * 10u128.pow(shift as u32);
    }
    let divisor = 10u128.pow((-shift) as u32);
    let (quotient, remainder) = (digits / divisor, digits % divisor);
    if remainder * 2 >= divisor {
        quotient + 1
    } else {
        quotient
    }
}

pub fn bahttext_kernel(value: f64) -> Result<ExcelText, WorksheetErrorCode> {
    if !value.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    // Negative amounts are spelled with a leading "ลบ" (minus), and an amount under one baht
    // omits the "ศูนย์บาท" (zero baht) part: BAHTTEXT(-5) is "ลบห้าบาทถ้วน", BAHTTEXT(0.25) is
    // "ยี่สิบห้าสตางค์" (live Excel 20430, W111-5 G8-07).
    let magnitude = value.abs();
    if magnitude > 9_999_999_999_999_999.0 {
        return Err(WorksheetErrorCode::Num);
    }
    let satang_total = bahttext_satang(magnitude);
    let baht = satang_total / 100;
    let satang = (satang_total % 100) as u32;
    let mut rendered = String::new();
    // Any negative value is prefixed, even one that rounds to zero ("ลบศูนย์บาทถ้วน").
    if value < 0.0 {
        rendered.push_str("ลบ");
    }
    if baht > 0 || satang == 0 {
        rendered.push_str(&render_thai_integer(baht));
        rendered.push_str("บาท");
    }
    if satang == 0 {
        rendered.push_str("ถ้วน");
    } else {
        rendered.push_str(&render_thai_under_million(satang, false));
        rendered.push_str("สตางค์");
    }
    Ok(ExcelText::from_utf16_code_units(
        rendered.encode_utf16().collect(),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConvertCategory {
    Length,
    Mass,
    Time,
    Pressure,
    Volume,
    Force,
    Energy,
    Power,
    Magnetism,
    Area,
    Information,
    Speed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LinearUnit {
    category: ConvertCategory,
    factor_to_base: f64,
    prefix_exponent: i32,
    binary_exponent: i32,
}

fn convert_direct_linear_unit(unit: &str) -> Option<LinearUnit> {
    match unit {
        "m" => Some(LinearUnit {
            category: ConvertCategory::Length,
            factor_to_base: 10_000_000_000.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "in" => Some(LinearUnit {
            category: ConvertCategory::Length,
            factor_to_base: 254_000_000.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "ft" => Some(LinearUnit {
            category: ConvertCategory::Length,
            factor_to_base: 3_048_000_000.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "yd" => Some(LinearUnit {
            category: ConvertCategory::Length,
            factor_to_base: 9_144_000_000.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "mi" => Some(LinearUnit {
            category: ConvertCategory::Length,
            factor_to_base: 16_093_440_000_000.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "Nmi" => Some(LinearUnit {
            category: ConvertCategory::Length,
            factor_to_base: 18_520_000_000_000.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "g" => Some(LinearUnit {
            category: ConvertCategory::Mass,
            factor_to_base: 1.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "lbm" => Some(LinearUnit {
            category: ConvertCategory::Mass,
            factor_to_base: 453.59237,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "ozm" => Some(LinearUnit {
            category: ConvertCategory::Mass,
            factor_to_base: 28.349_523_125,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "sec" => Some(LinearUnit {
            category: ConvertCategory::Time,
            factor_to_base: 1.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "mn" => Some(LinearUnit {
            category: ConvertCategory::Time,
            factor_to_base: 60.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "hr" => Some(LinearUnit {
            category: ConvertCategory::Time,
            factor_to_base: 3600.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "day" => Some(LinearUnit {
            category: ConvertCategory::Time,
            factor_to_base: 86_400.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "Pa" => Some(LinearUnit {
            category: ConvertCategory::Pressure,
            factor_to_base: 1.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "atm" => Some(LinearUnit {
            category: ConvertCategory::Pressure,
            factor_to_base: 101_325.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "psi" => Some(LinearUnit {
            category: ConvertCategory::Pressure,
            // Reciprocal of the public units-per-pascal table entry
            // 1.4503773773020920E-04, independently rounded to binary64.
            factor_to_base: f64::from_bits(0x40ba_eec1_ddf7_0f99),
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "l" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 1.0,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "tsp" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 0.004_928_921_593_75,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "tbs" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 0.014_786_764_781_25,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "oz" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 0.029_573_529_562_5,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "cup" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 0.236_588_236_5,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "pt" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 0.473_176_473,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "qt" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 0.946_352_946,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        "gal" => Some(LinearUnit {
            category: ConvertCategory::Volume,
            factor_to_base: 3.785_411_784,
            prefix_exponent: 0,
            binary_exponent: 0,
        }),
        _ => None,
    }
}

fn convert_prefix_exponent(prefix: &str) -> Option<i32> {
    match prefix {
        "Y" => Some(24),
        "Z" => Some(21),
        "E" => Some(18),
        "P" => Some(15),
        "T" => Some(12),
        "G" => Some(9),
        "M" => Some(6),
        "k" => Some(3),
        "h" => Some(2),
        "da" => Some(1),
        "d" => Some(-1),
        "c" => Some(-2),
        "m" => Some(-3),
        "u" => Some(-6),
        "n" => Some(-9),
        "p" => Some(-12),
        "f" => Some(-15),
        _ => None,
    }
}

/// Units beyond the original kernel: (name, category, factor to the category base, prefix power).
/// A prefix power of 0 means the unit takes no prefix; 1, 2 or 3 scales the prefix exponent
/// (km2 is 10^6 m2). Bases: m, g, sec, Pa, l, N, J, W, T, m2, bit, m/s.
const CONVERT_EXTRA_UNITS: &[(&str, ConvertCategory, f64, i32)] = &[
    ("sg", ConvertCategory::Mass, 14_593.902_937_206_36, 1),
    ("u", ConvertCategory::Mass, 1.660_538_782e-24, 1),
    ("grain", ConvertCategory::Mass, 0.064_798_91, 0),
    ("cwt", ConvertCategory::Mass, 45_359.237, 0),
    ("shweight", ConvertCategory::Mass, 45_359.237, 0),
    ("uk_cwt", ConvertCategory::Mass, 50_802.345_44, 0),
    ("lcwt", ConvertCategory::Mass, 50_802.345_44, 0),
    ("hweight", ConvertCategory::Mass, 50_802.345_44, 0),
    ("stone", ConvertCategory::Mass, 6_350.293_18, 0),
    ("ton", ConvertCategory::Mass, 907_184.74, 0),
    ("uk_ton", ConvertCategory::Mass, 1_016_046.908_8, 0),
    ("LTON", ConvertCategory::Mass, 1_016_046.908_8, 0),
    ("brton", ConvertCategory::Mass, 1_016_046.908_8, 0),
    ("ang", ConvertCategory::Length, 1.0, 1),
    ("ell", ConvertCategory::Length, 11_430_000_000.0, 0),
    ("ly", ConvertCategory::Length, 9.460_730_472_58e25, 1),
    ("parsec", ConvertCategory::Length, 3.085_677_581_491_37e26, 1),
    ("pc", ConvertCategory::Length, 3.085_677_581_491_37e26, 1),
    ("Picapt", ConvertCategory::Length, 3_527_777.777_777_778, 0),
    ("Pica", ConvertCategory::Length, 3_527_777.777_777_778, 0),
    ("pica", ConvertCategory::Length, 42_333_333.333_333_33, 0),
    ("survey_mi", ConvertCategory::Length, 16_093_472_186_944.0, 0),
    ("yr", ConvertCategory::Time, 31_557_600.0, 0),
    ("d", ConvertCategory::Time, 86_400.0, 0),
    ("min", ConvertCategory::Time, 60.0, 0),
    ("s", ConvertCategory::Time, 1.0, 1),
    ("p", ConvertCategory::Pressure, 1.0, 1),
    ("at", ConvertCategory::Pressure, 98_066.5, 1),
    ("mmHg", ConvertCategory::Pressure, 133.322_363_925, 0),
    ("Torr", ConvertCategory::Pressure, 133.322_368_421_052_63, 0),
    ("tspm", ConvertCategory::Volume, 0.005, 0),
    ("us_pt", ConvertCategory::Volume, 0.473_176_473, 0),
    ("uk_pt", ConvertCategory::Volume, 0.568_261_25, 0),
    ("uk_qt", ConvertCategory::Volume, 1.136_522_5, 0),
    ("uk_gal", ConvertCategory::Volume, 4.546_09, 0),
    ("L", ConvertCategory::Volume, 1.0, 1),
    ("lt", ConvertCategory::Volume, 1.0, 1),
    ("barrel", ConvertCategory::Volume, 158.987_294_928, 0),
    ("bushel", ConvertCategory::Volume, 35.239_070_166_88, 0),
    ("GRT", ConvertCategory::Volume, 2_831.684_659_2, 0),
    ("regton", ConvertCategory::Volume, 2_831.684_659_2, 0),
    ("MTON", ConvertCategory::Volume, 1_132.673_863_68, 0),
    ("N", ConvertCategory::Force, 1.0, 1),
    ("dyn", ConvertCategory::Force, 1.0e-5, 1),
    ("dy", ConvertCategory::Force, 1.0e-5, 1),
    ("lbf", ConvertCategory::Force, 4.448_221_615_260_5, 0),
    ("pond", ConvertCategory::Force, 0.009_806_65, 1),
    ("J", ConvertCategory::Energy, 1.0, 1),
    ("e", ConvertCategory::Energy, 1.0e-7, 1),
    ("c", ConvertCategory::Energy, 4.184, 1),
    ("cal", ConvertCategory::Energy, 4.186_8, 1),
    ("eV", ConvertCategory::Energy, 1.602_176_487e-19, 1),
    ("ev", ConvertCategory::Energy, 1.602_176_487e-19, 1),
    ("HPh", ConvertCategory::Energy, 2_684_519.537_696_172_8, 0),
    ("hh", ConvertCategory::Energy, 2_684_519.537_696_172_8, 0),
    ("Wh", ConvertCategory::Energy, 3_600.0, 1),
    ("wh", ConvertCategory::Energy, 3_600.0, 1),
    ("flb", ConvertCategory::Energy, 1.355_817_948_331_400_4, 0),
    ("BTU", ConvertCategory::Energy, 1_055.055_852_62, 0),
    ("btu", ConvertCategory::Energy, 1_055.055_852_62, 0),
    ("W", ConvertCategory::Power, 1.0, 1),
    ("w", ConvertCategory::Power, 1.0, 1),
    ("HP", ConvertCategory::Power, 745.699_871_582_270_2, 0),
    ("h", ConvertCategory::Power, 745.699_871_582_270_2, 0),
    ("PS", ConvertCategory::Power, 735.498_75, 0),
    ("T", ConvertCategory::Magnetism, 1.0, 1),
    ("ga", ConvertCategory::Magnetism, 1.0e-4, 1),
    ("m2", ConvertCategory::Area, 1.0, 2),
    ("m^2", ConvertCategory::Area, 1.0, 2),
    ("ha", ConvertCategory::Area, 1.0e4, 0),
    ("ar", ConvertCategory::Area, 100.0, 0),
    ("Morgen", ConvertCategory::Area, 2_500.0, 0),
    ("uk_acre", ConvertCategory::Area, 4_046.856_422_4, 0),
    ("us_acre", ConvertCategory::Area, 4_046.872_609_874_25, 0),
    ("ang2", ConvertCategory::Area, 1.0e-20, 2),
    ("ang^2", ConvertCategory::Area, 1.0e-20, 2),
    ("ft2", ConvertCategory::Area, 0.092_903_04, 0),
    ("ft^2", ConvertCategory::Area, 0.092_903_04, 0),
    ("in2", ConvertCategory::Area, 0.000_645_16, 0),
    ("in^2", ConvertCategory::Area, 0.000_645_16, 0),
    ("ly2", ConvertCategory::Area, 8.951_73e31, 2),
    ("ly^2", ConvertCategory::Area, 8.951_73e31, 2),
    ("mi2", ConvertCategory::Area, 2_589_988.110_336, 0),
    ("mi^2", ConvertCategory::Area, 2_589_988.110_336, 0),
    ("Nmi2", ConvertCategory::Area, 3_429_904.0, 0),
    ("Nmi^2", ConvertCategory::Area, 3_429_904.0, 0),
    ("Picapt2", ConvertCategory::Area, 1.244_598_765_432_099e-7, 0),
    ("Picapt^2", ConvertCategory::Area, 1.244_598_765_432_099e-7, 0),
    ("Pica2", ConvertCategory::Area, 1.244_598_765_432_099e-7, 0),
    ("Pica^2", ConvertCategory::Area, 1.244_598_765_432_099e-7, 0),
    ("yd2", ConvertCategory::Area, 0.836_127_36, 0),
    ("yd^2", ConvertCategory::Area, 0.836_127_36, 0),
    ("bit", ConvertCategory::Information, 1.0, 1),
    ("byte", ConvertCategory::Information, 8.0, 1),
    ("m/s", ConvertCategory::Speed, 1.0, 1),
    ("m/sec", ConvertCategory::Speed, 1.0, 1),
    ("m/h", ConvertCategory::Speed, 1.0 / 3_600.0, 1),
    ("m/hr", ConvertCategory::Speed, 1.0 / 3_600.0, 1),
    ("mph", ConvertCategory::Speed, 0.447_04, 0),
    ("kn", ConvertCategory::Speed, 1_852.0 / 3_600.0, 0),
    ("admkn", ConvertCategory::Speed, 1_852.184 / 3_600.0, 0),
];

/// Cubic units, in litres: (name, litres per unit, prefix power).
const CONVERT_CUBIC_UNITS: &[(&str, f64, i32)] = &[
    ("ang3", 1.0e-27, 3),
    ("ang^3", 1.0e-27, 3),
    ("ft3", 28.316_846_592, 0),
    ("ft^3", 28.316_846_592, 0),
    ("in3", 0.016_387_064, 0),
    ("in^3", 0.016_387_064, 0),
    ("ly3", 8.467_8e47, 3),
    ("ly^3", 8.467_8e47, 3),
    ("m3", 1_000.0, 3),
    ("m^3", 1_000.0, 3),
    ("mi3", 4_168_181_825.440_579_6, 0),
    ("mi^3", 4_168_181_825.440_579_6, 0),
    ("yd3", 764.554_857_984, 0),
    ("yd^3", 764.554_857_984, 0),
    ("Nmi3", 6_352_182_208_000.0, 0),
    ("Nmi^3", 6_352_182_208_000.0, 0),
    ("Picapt3", 4.390_5e-8, 0),
    ("Picapt^3", 4.390_5e-8, 0),
    ("Pica3", 4.390_5e-8, 0),
    ("Pica^3", 4.390_5e-8, 0),
];

/// Metric prefix exponent, or binary exponent for the information prefixes.
fn convert_any_prefix(prefix: &str, binary_allowed: bool) -> Option<(i32, i32)> {
    if let Some(exponent) = convert_prefix_exponent(prefix) {
        return Some((exponent, 0));
    }
    match prefix {
        "a" => Some((-18, 0)),
        "z" => Some((-21, 0)),
        "y" => Some((-24, 0)),
        "e" => Some((1, 0)),
        "ki" if binary_allowed => Some((0, 10)),
        "Mi" if binary_allowed => Some((0, 20)),
        "Gi" if binary_allowed => Some((0, 30)),
        "Ti" if binary_allowed => Some((0, 40)),
        "Pi" if binary_allowed => Some((0, 50)),
        "Ei" if binary_allowed => Some((0, 60)),
        "Zi" if binary_allowed => Some((0, 70)),
        "Yi" if binary_allowed => Some((0, 80)),
        _ => None,
    }
}

fn convert_extra_unit(unit: &str) -> Option<(ConvertCategory, f64, i32)> {
    if let Some(row) = CONVERT_EXTRA_UNITS.iter().find(|row| row.0 == unit) {
        return Some((row.1, row.2, row.3));
    }
    CONVERT_CUBIC_UNITS
        .iter()
        .find(|row| row.0 == unit)
        .map(|row| (ConvertCategory::Volume, row.1, row.2))
}

fn convert_linear_unit(unit: &str) -> Option<LinearUnit> {
    if let Some(direct) = convert_direct_linear_unit(unit) {
        return Some(direct);
    }
    if let Some((category, factor_to_base, _)) = convert_extra_unit(unit) {
        return Some(LinearUnit {
            category,
            factor_to_base,
            prefix_exponent: 0,
            binary_exponent: 0,
        });
    }
    for base in ["sec", "Pa", "m", "g", "l"] {
        if let Some(prefix) = unit.strip_suffix(base) {
            if let Some((exponent, _)) = convert_any_prefix(prefix, false) {
                let mut resolved = convert_direct_linear_unit(base)?;
                resolved.prefix_exponent = exponent;
                return Some(resolved);
            }
        }
    }
    // Longest base first, so "km/h" finds "m/h" before any shorter suffix.
    let mut best: Option<(usize, LinearUnit)> = None;
    let names = CONVERT_EXTRA_UNITS
        .iter()
        .map(|row| (row.0, row.1, row.2, row.3))
        .chain(CONVERT_CUBIC_UNITS.iter().map(|row| (row.0, ConvertCategory::Volume, row.1, row.2)));
    for (name, category, factor, power) in names {
        if power == 0 || name.len() >= unit.len() {
            continue;
        }
        let Some(prefix) = unit.strip_suffix(name) else {
            continue;
        };
        let binary_allowed = category == ConvertCategory::Information;
        let Some((decimal, binary)) = convert_any_prefix(prefix, binary_allowed) else {
            continue;
        };
        if best.as_ref().is_some_and(|(len, _)| *len >= name.len()) {
            continue;
        }
        best = Some((
            name.len(),
            LinearUnit {
                category,
                factor_to_base: factor,
                prefix_exponent: decimal * power,
                binary_exponent: binary,
            },
        ));
    }
    best.map(|(_, unit)| unit)
}

const CONVERT_DECIMAL_POW10: [f64; 79] = [
    1.0e-39, 1.0e-38, 1.0e-37, 1.0e-36, 1.0e-35, 1.0e-34, 1.0e-33, 1.0e-32, 1.0e-31, 1.0e-30,
    1.0e-29, 1.0e-28, 1.0e-27, 1.0e-26, 1.0e-25, 1.0e-24, 1.0e-23, 1.0e-22, 1.0e-21, 1.0e-20,
    1.0e-19, 1.0e-18, 1.0e-17, 1.0e-16, 1.0e-15, 1.0e-14, 1.0e-13, 1.0e-12, 1.0e-11, 1.0e-10,
    1.0e-9, 1.0e-8, 1.0e-7, 1.0e-6, 1.0e-5, 1.0e-4, 1.0e-3, 1.0e-2, 1.0e-1, 1.0e0, 1.0e1, 1.0e2,
    1.0e3, 1.0e4, 1.0e5, 1.0e6, 1.0e7, 1.0e8, 1.0e9, 1.0e10, 1.0e11, 1.0e12, 1.0e13, 1.0e14,
    1.0e15, 1.0e16, 1.0e17, 1.0e18, 1.0e19, 1.0e20, 1.0e21, 1.0e22, 1.0e23, 1.0e24, 1.0e25, 1.0e26,
    1.0e27, 1.0e28, 1.0e29, 1.0e30, 1.0e31, 1.0e32, 1.0e33, 1.0e34, 1.0e35, 1.0e36, 1.0e37, 1.0e38,
    1.0e39,
];

fn convert_decimal_power10(exponent: i32) -> f64 {
    if (-39..=39).contains(&exponent) {
        return CONVERT_DECIMAL_POW10[(exponent + 39) as usize];
    }
    // Correctly rounded decimal literal, as the table above.
    format!("1e{exponent}").parse().unwrap_or(f64::INFINITY)
}

fn convert_temperature(value: f64, from: &str, to: &str) -> Option<f64> {
    match (from, to) {
        (left, right) if left == right && matches!(left, "K" | "C" | "F" | "kel" | "cel" | "fah" | "Rank" | "Reau") => Some(value),
        ("K", "C") => Some(value - 273.15),
        ("C", "K") => Some(value + 273.15),
        ("K", "F") => Some((value - 273.15) * 1.8 + 32.0),
        ("F", "K") => Some((value - 32.0) / 1.8 + 273.15),
        ("C", "F") => Some(value * 1.8 + 32.0),
        ("F", "C") => Some((value - 32.0) / 1.8),
        _ => {
            let kelvin = convert_to_kelvin(value, from)?;
            convert_from_kelvin(kelvin, to)
        }
    }
}

fn convert_to_kelvin(value: f64, unit: &str) -> Option<f64> {
    match unit {
        "K" | "kel" => Some(value),
        "C" | "cel" => Some(value + 273.15),
        "F" | "fah" => Some((value + 459.67) / 1.8),
        "Rank" => Some(value / 1.8),
        "Reau" => Some(value * 1.25 + 273.15),
        _ => None,
    }
}

fn convert_from_kelvin(kelvin: f64, unit: &str) -> Option<f64> {
    match unit {
        "K" | "kel" => Some(kelvin),
        "C" | "cel" => Some(kelvin - 273.15),
        "F" | "fah" => Some(kelvin * 1.8 - 459.67),
        "Rank" => Some(kelvin * 1.8),
        "Reau" => Some((kelvin - 273.15) * 0.8),
        _ => None,
    }
}

pub fn convert_kernel(
    number: f64,
    from_unit: &str,
    to_unit: &str,
) -> Result<f64, WorksheetErrorCode> {
    if !number.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    let from = from_unit.trim();
    let to = to_unit.trim();
    if let Some(converted) = convert_temperature(number, from, to) {
        return Ok(converted);
    }
    let from = convert_linear_unit(from).ok_or(WorksheetErrorCode::NA)?;
    let to = convert_linear_unit(to).ok_or(WorksheetErrorCode::NA)?;
    if from.category != to.category {
        return Err(WorksheetErrorCode::NA);
    }
    // Frozen W109 G4-05 graph, selected before and exact on the disjoint
    // 10,418-row publication check. Every arithmetic site is an x87 PC64 op
    // followed by a binary64 store; prefix scaling is a separate final site.
    let product = excel_x87_mul(number, from.factor_to_base);
    let core = excel_x87_div(product, to.factor_to_base);
    let prefix_delta = convert_decimal_power10(from.prefix_exponent - to.prefix_exponent);
    let scaled = excel_x87_mul(core, prefix_delta);
    let binary = from.binary_exponent - to.binary_exponent;
    if binary == 0 {
        return Ok(scaled);
    }
    Ok(scaled * 2.0_f64.powi(binary))
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct EuroCurrency {
    rate: f64,
    decimals: i32,
}

fn euro_currency(code: &str) -> Option<EuroCurrency> {
    match code {
        "EUR" => Some(EuroCurrency {
            rate: 1.0,
            decimals: 2,
        }),
        "ATS" => Some(EuroCurrency {
            rate: 13.7603,
            decimals: 2,
        }),
        "BEF" => Some(EuroCurrency {
            rate: 40.3399,
            decimals: 0,
        }),
        "DEM" => Some(EuroCurrency {
            rate: 1.95583,
            decimals: 2,
        }),
        "ESP" => Some(EuroCurrency {
            rate: 166.386,
            decimals: 0,
        }),
        "FIM" => Some(EuroCurrency {
            rate: 5.94573,
            decimals: 2,
        }),
        "FRF" => Some(EuroCurrency {
            rate: 6.55957,
            decimals: 2,
        }),
        "GRD" => Some(EuroCurrency {
            rate: 340.75,
            decimals: 0,
        }),
        "IEP" => Some(EuroCurrency {
            rate: 0.787564,
            decimals: 2,
        }),
        "ITL" => Some(EuroCurrency {
            rate: 1936.27,
            decimals: 0,
        }),
        "LUF" => Some(EuroCurrency {
            rate: 40.3399,
            decimals: 0,
        }),
        "NLG" => Some(EuroCurrency {
            rate: 2.20371,
            decimals: 2,
        }),
        "PTE" => Some(EuroCurrency {
            rate: 200.482,
            decimals: 2,
        }),
        _ => None,
    }
}

fn round_to_decimals(value: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    (value * scale).round() / scale
}

fn round_to_significant_digits(value: f64, digits: usize) -> f64 {
    if value == 0.0 {
        return 0.0;
    }
    let exponent = crt_log10(value.abs()).floor();
    let scale = crt_pow(10_f64, (digits as f64) - exponent - 1.0);
    (value * scale).round() / scale
}

pub fn euroconvert_kernel(
    number: f64,
    source: &str,
    target: &str,
    full_precision: Option<bool>,
    triangulation_precision: Option<f64>,
) -> Result<f64, WorksheetErrorCode> {
    if !number.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    let source = source.trim().to_ascii_uppercase();
    let target = target.trim().to_ascii_uppercase();
    let source_currency = euro_currency(&source).ok_or(WorksheetErrorCode::NA)?;
    let target_currency = euro_currency(&target).ok_or(WorksheetErrorCode::NA)?;
    let tri_digits = match triangulation_precision {
        None => None,
        Some(raw) if !raw.is_finite() => return Err(WorksheetErrorCode::Num),
        Some(raw) => {
            let digits = raw.trunc() as i64;
            if !(3..=15).contains(&digits) {
                return Err(WorksheetErrorCode::Num);
            }
            Some(digits as usize)
        }
    };
    let mut euro_intermediate = if source == "EUR" {
        number
    } else {
        number / source_currency.rate
    };
    if source != "EUR" && target != "EUR" {
        if let Some(digits) = tri_digits {
            euro_intermediate = round_to_significant_digits(euro_intermediate, digits);
        }
    }
    let converted = if target == "EUR" {
        euro_intermediate
    } else {
        euro_intermediate * target_currency.rate
    };
    Ok(if full_precision.unwrap_or(false) {
        converted
    } else {
        round_to_decimals(converted, target_currency.decimals)
    })
}

pub fn percentof_kernel(subset_sum: f64, total_sum: f64) -> Result<f64, WorksheetErrorCode> {
    if !subset_sum.is_finite() || !total_sum.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    if total_sum == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    Ok(subset_sum / total_sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        let delta = (actual - expected).abs();
        assert!(
            delta <= tolerance,
            "expected {expected}, got {actual}, delta {delta}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bahttext_renders_integer_and_satang_lanes() {
        assert_eq!(
            bahttext_kernel(1234.0).unwrap().to_string_lossy(),
            "หนึ่งพันสองร้อยสามสิบสี่บาทถ้วน"
        );
        assert_eq!(
            bahttext_kernel(1234.56).unwrap().to_string_lossy(),
            "หนึ่งพันสองร้อยสามสิบสี่บาทห้าสิบหกสตางค์"
        );
        assert_eq!(
            bahttext_kernel(21.01).unwrap().to_string_lossy(),
            "ยี่สิบเอ็ดบาทหนึ่งสตางค์"
        );
        // Excel spells negatives with a leading "ลบ" (live Excel 20430, W111-5 G8-07); this
        // assertion used to expect #NUM!.
        assert_eq!(
            bahttext_kernel(-1.0).unwrap().to_string_lossy(),
            "ลบหนึ่งบาทถ้วน"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn convert_matches_bounded_catalog_examples() {
        assert_close(
            convert_kernel(1.0, "lbm", "kg").unwrap(),
            0.453_592_37,
            1.0e-12,
        );
        assert_close(convert_kernel(68.0, "F", "C").unwrap(), 20.0, 1.0e-12);
        assert_close(convert_kernel(3.5, "km", "m").unwrap(), 3500.0, 1.0e-9);
        assert_close(convert_kernel(500.0, "ml", "l").unwrap(), 0.5, 1.0e-12);
        assert_eq!(
            convert_kernel(2.5, "ft", "sec"),
            Err(WorksheetErrorCode::NA)
        );
        // Excel answers stone (dc-e053w); it was #N/A before.
        assert_close(convert_kernel(1.0, "stone", "kg").unwrap(), 6.35029318, 1.0e-12);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn convert_v3_graph_matches_banked_refinement_and_publication_bit_pins() {
        // W109 G4-05: discovery/retired-bank, retired-v2, refinement-only v3,
        // and frozen disjoint publication witnesses. The publication rows pin
        // both the first-product and quotient PC64-to-f64 store sites.
        let rows = [
            // Discovery bank: prefix-final staging.
            (0x3ff0_0000_0000_0000, "El", "Gl", 0x41cd_cd65_0000_0000),
            // Retired v1: independently rounded reciprocal pressure factor.
            (0xc3a1_b121_9d59_f352, "atm", "psi", 0xc3e0_3ffe_1b65_b53b),
            // Retired v2's sole miss, later used only as refinement evidence.
            (0x457b_c2d0_0cc5_6eb2, "nm", "Pm", 0x4080_c7cd_ff92_ed2e),
            // Refinement-only cross-pair replay of the exposed mantissa.
            (0x457b_c2d0_0cc5_6eaa, "fm", "Gm", 0x4080_c7cd_ff92_ed29),
            // Frozen publication: first and second length sites.
            (0x410e_b5cd_ddec_4445, "Pm", "um", 0x456a_0335_0818_112b),
            (0xc5ac_d796_2a1d_b89f, "um", "ft", 0xc488_ce45_a4fc_f02a),
            // Frozen publication: first and second mass sites.
            (0x3336_e4da_7fdb_ec42, "ozm", "pg", 0x3602_7255_d603_9ff2),
            (0x3e42_df4c_87b1_8c3c, "Yg", "lbm", 0x42b1_9ef4_6fc2_69d0),
            // Frozen publication: first and second pressure sites.
            (0xbb5c_7a76_8454_e9e2, "atm", "TPa", 0xb9e8_34b7_65b6_e8c4),
            (0x3100_f06d_910e_68f2, "TPa", "atm", 0x3273_edd3_686e_d878),
            // Frozen publication: first and second volume sites.
            (0xc2d4_2d58_985e_b212, "tbs", "gal", 0xc254_2d58_985e_b213),
            (0xc9da_49b8_6a4f_4ebc, "El", "qt", 0xcd98_17ff_2f5c_fdc9),
            // Time has no candidate-disagreement rows, so pin independent
            // all-pair prefix coverage from the same publication check.
            (0x34cd_87bc_9caa_c616, "Esec", "Gsec", 0x36ab_808d_b2b1_b804),
        ];
        for (number_bits, from, to, expected_bits) in rows {
            let actual = convert_kernel(f64::from_bits(number_bits), from, to)
                .unwrap_or_else(|error| panic!("{from}->{to} unexpectedly failed: {error:?}"));
            assert_eq!(actual.to_bits(), expected_bits, "{from}->{to}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn convert_answers_where_excel_20625_answers_gt2_rows() {
        // Excel 16.0.20625 answers (bank rows gt2/CONVERT.json); each was #N/A.
        let rows = [
            (1.0, "byte", "bit", 0x4020_0000_0000_0000),
            (1.0, "kibyte", "byte", 0x4090_0000_0000_0000),
            (100.0, "km/h", "m/s", 0x403b_c71c_71c7_1c71),
            (1.0, "km2", "m2", 0x412e_8480_0000_0000),
            (1.0, "ha", "m^2", 0x40c3_8800_0000_0000),
            (1.0, "cal", "J", 0x4010_bf48_7fcb_923a),
        ];
        for (number, from, to, bits) in rows {
            let actual = convert_kernel(number, from, to)
                .unwrap_or_else(|error| panic!("{from}->{to}: {error:?}"));
            assert_eq!(actual.to_bits(), bits, "{from}->{to}");
        }
        assert_eq!(convert_kernel(1.0, "ft", "J"), Err(WorksheetErrorCode::NA));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn convert_v3_pins_direct_temperature_routes_and_unsupported_bar() {
        // The direct C->F route differs by three ULP from composition through
        // Kelvin for this frozen publication witness.
        let celsius = f64::from_bits(0xbfb8_e95e_2dd6_11af);
        assert_eq!(
            convert_kernel(celsius, "C", "F").unwrap().to_bits(),
            0x403f_d328_bce0_b1e0
        );
        assert_eq!(
            convert_kernel(1.0, "bar", "Pa"),
            Err(WorksheetErrorCode::NA)
        );
        assert_eq!(
            convert_kernel(1.0, "Pa", "bar"),
            Err(WorksheetErrorCode::NA)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn euroconvert_supports_default_rounding_and_full_precision() {
        assert_close(
            euroconvert_kernel(10.0, "DEM", "EUR", None, None).unwrap(),
            5.11,
            1.0e-12,
        );
        assert_close(
            euroconvert_kernel(10.0, "DEM", "EUR", Some(true), None).unwrap(),
            10.0 / 1.95583,
            1.0e-12,
        );
        assert_close(
            euroconvert_kernel(10.0, "DEM", "FRF", Some(true), Some(6.0)).unwrap(),
            round_to_significant_digits(10.0 / 1.95583, 6) * 6.55957,
            1.0e-12,
        );
        assert_eq!(
            euroconvert_kernel(10.0, "DEM", "USD", None, None),
            Err(WorksheetErrorCode::NA)
        );
        assert_eq!(
            euroconvert_kernel(10.0, "DEM", "FRF", None, Some(2.0)),
            Err(WorksheetErrorCode::Num)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentof_maps_ratio_and_div0() {
        assert_close(percentof_kernel(15.0, 60.0).unwrap(), 0.25, 1.0e-12);
        assert_eq!(percentof_kernel(1.0, 0.0), Err(WorksheetErrorCode::Div0));
    }

    /// W111-5 G8-07, live Excel 20430 strings: negatives, amounts under one baht, decimal
    /// half-up satang after 15-digit rounding, and "เอ็ด" across million groups.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bahttext_matches_excel_edge_strings() {
        let t = |v: f64| bahttext_kernel(v).unwrap().to_string_lossy();
        assert_eq!(t(-5.0), "ลบห้าบาทถ้วน");
        assert_eq!(t(-0.001), "ลบศูนย์บาทถ้วน");
        assert_eq!(t(-0.0), "ศูนย์บาทถ้วน");
        assert_eq!(t(0.25), "ยี่สิบห้าสตางค์");
        assert_eq!(t(1.005), "หนึ่งบาทหนึ่งสตางค์");
        assert_eq!(t(2.675), "สองบาทหกสิบแปดสตางค์");
        assert_eq!(t(0.995), "หนึ่งบาทถ้วน");
        assert_eq!(t(9999999999999998.0), "หนึ่งหมื่นล้านล้านบาทถ้วน");
        assert_eq!(t(1000001.0), "หนึ่งล้านเอ็ดบาทถ้วน");
        assert_eq!(t(21.0), "ยี่สิบเอ็ดบาทถ้วน");
    }
}
