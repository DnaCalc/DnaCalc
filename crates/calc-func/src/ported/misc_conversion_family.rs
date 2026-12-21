use crate::ported::excel_numeric::crt_log10;
use crate::ported::excel_numeric::crt_pow;
use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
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

/// Units beyond the direct ones: (name, category, factor to the category's base unit, prefix
/// power). Every factor is Excel 16.0.20625's own: `CONVERT(1, unit, base)` asked through Touchstone
/// (dc-e053w; ~/codex-runs/fc3/probes/conv.json), the arithmetic being `number * from / to` as in
/// [`convert_kernel`], which reproduces all 7,426 numeric answers of the 10,761 probe calls
/// bit for bit. The bases are the units Excel's table stores 1.0 for: g, sec, Pa, l, ang (so the
/// metre is 1e10), dyn (the newton is 1e5), e (the joule is 1e7), W, T, ang2 (the square metre is
/// 1e20), bit and m/s. A prefix power of 0 means the unit takes no prefix; 1, 2 or 3 scales the
/// prefix exponent (km2 is 10^6 m2; Excel takes a prefix on exactly the units that carry a power
/// here and on the direct units m, g, sec, Pa, l and atm).
const CONVERT_EXTRA_UNITS: &[(&str, ConvertCategory, f64, i32)] = &[
    ("sg", ConvertCategory::Mass, 14593.902937206363, 0),
    ("u", ConvertCategory::Mass, 1.660538782e-24, 1),
    ("grain", ConvertCategory::Mass, 0.06479891, 0),
    ("cwt", ConvertCategory::Mass, 45359.237, 0),
    ("shweight", ConvertCategory::Mass, 45359.237, 0),
    ("uk_cwt", ConvertCategory::Mass, 50802.34544, 0),
    ("lcwt", ConvertCategory::Mass, 50802.34544, 0),
    ("hweight", ConvertCategory::Mass, 50802.34544, 0),
    ("stone", ConvertCategory::Mass, 6350.29318, 0),
    ("ton", ConvertCategory::Mass, 907184.74, 0),
    ("uk_ton", ConvertCategory::Mass, 1016046.9088, 0),
    ("LTON", ConvertCategory::Mass, 1016046.9088, 0),
    ("brton", ConvertCategory::Mass, 1016046.9088, 0),
    ("ang", ConvertCategory::Length, 1.0, 1),
    ("ell", ConvertCategory::Length, 11430000000.0, 0),
    ("ly", ConvertCategory::Length, 9.4607304725808e+25, 1),
    ("parsec", ConvertCategory::Length, 3.0856775812815533e+26, 1),
    ("pc", ConvertCategory::Length, 3.0856775812815533e+26, 1),
    ("Pica", ConvertCategory::Length, 3527777.777777778, 0),
    ("Picapt", ConvertCategory::Length, 3527777.777777778, 0),
    ("pica", ConvertCategory::Length, 42333333.333333336, 0),
    ("survey_mi", ConvertCategory::Length, 16093472186944.373, 0),
    ("yr", ConvertCategory::Time, 31557600.0, 0),
    ("d", ConvertCategory::Time, 86400.0, 0),
    ("min", ConvertCategory::Time, 60.0, 0),
    ("s", ConvertCategory::Time, 1.0, 1),
    ("p", ConvertCategory::Pressure, 1.0, 1),
    ("at", ConvertCategory::Pressure, 101325.0, 1),
    ("mmHg", ConvertCategory::Pressure, 133.322, 1),
    ("Torr", ConvertCategory::Pressure, 133.32236842105263, 0),
    ("N", ConvertCategory::Force, 100000.0, 1),
    ("dyn", ConvertCategory::Force, 1.0, 1),
    ("dy", ConvertCategory::Force, 1.0, 1),
    ("lbf", ConvertCategory::Force, 444822.16152605, 0),
    ("pond", ConvertCategory::Force, 980.665, 1),
    ("J", ConvertCategory::Energy, 10000000.0, 1),
    ("e", ConvertCategory::Energy, 1.0, 1),
    ("c", ConvertCategory::Energy, 41840000.0, 1),
    ("cal", ConvertCategory::Energy, 41868000.0, 1),
    ("eV", ConvertCategory::Energy, 1.602176487e-12, 1),
    ("ev", ConvertCategory::Energy, 1.602176487e-12, 1),
    ("HPh", ConvertCategory::Energy, 26845195376961.73, 0),
    ("hh", ConvertCategory::Energy, 26845195376961.73, 0),
    ("Wh", ConvertCategory::Energy, 36000000000.0, 1),
    ("wh", ConvertCategory::Energy, 36000000000.0, 1),
    ("flb", ConvertCategory::Energy, 13558179.483314004, 0),
    ("BTU", ConvertCategory::Energy, 10550558526.2, 0),
    ("btu", ConvertCategory::Energy, 10550558526.2, 0),
    ("HP", ConvertCategory::Power, 745.6998715822702, 0),
    ("h", ConvertCategory::Power, 745.6998715822702, 0),
    ("PS", ConvertCategory::Power, 735.49875, 0),
    ("W", ConvertCategory::Power, 1.0, 1),
    ("w", ConvertCategory::Power, 1.0, 1),
    ("T", ConvertCategory::Magnetism, 10000.0, 1),
    ("ga", ConvertCategory::Magnetism, 1.0, 1),
    ("ang3", ConvertCategory::Volume, 1e-27, 3),
    ("ang^3", ConvertCategory::Volume, 1e-27, 3),
    ("barrel", ConvertCategory::Volume, 158.987294928, 0),
    ("bushel", ConvertCategory::Volume, 35.23907016688, 0),
    ("in3", ConvertCategory::Volume, 0.016387064, 0),
    ("in^3", ConvertCategory::Volume, 0.016387064, 0),
    ("ft3", ConvertCategory::Volume, 28.316846592, 0),
    ("ft^3", ConvertCategory::Volume, 28.316846592, 0),
    ("ly3", ConvertCategory::Volume, 8.467866646237152e+50, 0),
    ("ly^3", ConvertCategory::Volume, 8.467866646237152e+50, 0),
    ("m3", ConvertCategory::Volume, 1000.0, 3),
    ("m^3", ConvertCategory::Volume, 1000.0, 3),
    ("mi3", ConvertCategory::Volume, 4168181825440.5796, 0),
    ("mi^3", ConvertCategory::Volume, 4168181825440.5796, 0),
    ("yd3", ConvertCategory::Volume, 764.554857984, 0),
    ("yd^3", ConvertCategory::Volume, 764.554857984, 0),
    ("Nmi3", ConvertCategory::Volume, 6352182208000.0, 0),
    ("Nmi^3", ConvertCategory::Volume, 6352182208000.0, 0),
    ("Picapt3", ConvertCategory::Volume, 4.39039566186557e-08, 0),
    ("Picapt^3", ConvertCategory::Volume, 4.39039566186557e-08, 0),
    ("Pica3", ConvertCategory::Volume, 4.39039566186557e-08, 0),
    ("Pica^3", ConvertCategory::Volume, 4.39039566186557e-08, 0),
    ("GRT", ConvertCategory::Volume, 2831.6846592, 0),
    ("regton", ConvertCategory::Volume, 2831.6846592, 0),
    ("MTON", ConvertCategory::Volume, 1132.67386368, 0),
    ("tspm", ConvertCategory::Volume, 0.005, 0),
    ("us_pt", ConvertCategory::Volume, 0.473176473, 0),
    ("uk_pt", ConvertCategory::Volume, 0.56826125, 1),
    ("uk_qt", ConvertCategory::Volume, 1.1365225, 0),
    ("uk_gal", ConvertCategory::Volume, 4.54609, 0),
    ("L", ConvertCategory::Volume, 1.0, 1),
    ("lt", ConvertCategory::Volume, 1.0, 1),
    ("ang2", ConvertCategory::Area, 1.0, 2),
    ("ang^2", ConvertCategory::Area, 1.0, 2),
    ("ar", ConvertCategory::Area, 1e+22, 1),
    ("ft2", ConvertCategory::Area, 9.290304e+18, 0),
    ("ft^2", ConvertCategory::Area, 9.290304e+18, 0),
    ("ha", ConvertCategory::Area, 1e+24, 0),
    ("in2", ConvertCategory::Area, 6.4516e+16, 0),
    ("in^2", ConvertCategory::Area, 6.4516e+16, 0),
    ("ly2", ConvertCategory::Area, 8.95054210748189e+51, 0),
    ("ly^2", ConvertCategory::Area, 8.95054210748189e+51, 0),
    ("m2", ConvertCategory::Area, 1e+20, 2),
    ("m^2", ConvertCategory::Area, 1e+20, 2),
    ("Morgen", ConvertCategory::Area, 2.5e+23, 0),
    ("mi2", ConvertCategory::Area, 2.589988110336e+26, 0),
    ("mi^2", ConvertCategory::Area, 2.589988110336e+26, 0),
    ("Nmi2", ConvertCategory::Area, 3.429904e+26, 0),
    ("Nmi^2", ConvertCategory::Area, 3.429904e+26, 0),
    ("Picapt2", ConvertCategory::Area, 12445216049382.715, 0),
    ("Picapt^2", ConvertCategory::Area, 12445216049382.715, 0),
    ("Pica2", ConvertCategory::Area, 12445216049382.715, 0),
    ("Pica^2", ConvertCategory::Area, 12445216049382.715, 0),
    ("yd2", ConvertCategory::Area, 8.3612736e+19, 0),
    ("yd^2", ConvertCategory::Area, 8.3612736e+19, 0),
    ("us_acre", ConvertCategory::Area, 4.046872609874252e+23, 0),
    ("uk_acre", ConvertCategory::Area, 4.0468564224e+23, 0),
    ("bit", ConvertCategory::Information, 1.0, 1),
    ("byte", ConvertCategory::Information, 8.0, 1),
    ("m/h", ConvertCategory::Speed, 0.0002777777777777778, 1),
    ("m/hr", ConvertCategory::Speed, 0.0002777777777777778, 1),
    ("m/s", ConvertCategory::Speed, 1.0, 1),
    ("m/sec", ConvertCategory::Speed, 1.0, 1),
    ("mph", ConvertCategory::Speed, 0.44704, 1),
    ("kn", ConvertCategory::Speed, 0.5144444444444445, 0),
    ("admkn", ConvertCategory::Speed, 0.5147733333333333, 0),
    ("atm", ConvertCategory::Pressure, 101_325.0, 1),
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
    None
}

/// Every reading of `unit` as a unit with a prefix, in the order Excel's name matching prefers:
/// the exact names first, then a prefix on the direct units m, g, sec, Pa and l, then a prefix on
/// the table's units, the longer unit name first. "pc" is the parsec and also pico-"c" (the
/// calorie), which CONVERT(2.5, "pc", "c") needs (Excel 20625).
fn convert_linear_readings(unit: &str) -> Vec<LinearUnit> {
    let mut readings: Vec<LinearUnit> = Vec::new();
    if let Some(direct) = convert_direct_linear_unit(unit) {
        readings.push(direct);
    }
    if let Some((category, factor_to_base, _)) = convert_extra_unit(unit) {
        readings.push(LinearUnit {
            category,
            factor_to_base,
            prefix_exponent: 0,
            binary_exponent: 0,
        });
    }
    for base in ["sec", "Pa", "m", "g", "l"] {
        if let Some(prefix) = unit.strip_suffix(base)
            && let Some((exponent, _)) = convert_any_prefix(prefix, false)
            && let Some(mut resolved) = convert_direct_linear_unit(base)
        {
            resolved.prefix_exponent = exponent;
            readings.push(resolved);
        }
    }
    let mut prefixed: Vec<(usize, LinearUnit)> = Vec::new();
    for (name, category, factor, power) in CONVERT_EXTRA_UNITS.iter().map(|row| (row.0, row.1, row.2, row.3)) {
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
        prefixed.push((
            name.len(),
            LinearUnit {
                category,
                factor_to_base: factor,
                prefix_exponent: decimal * power,
                binary_exponent: binary,
            },
        ));
    }
    // Longest base first, so "km/h" finds "m/h" before any shorter suffix.
    prefixed.sort_by_key(|(length, _)| std::cmp::Reverse(*length));
    readings.extend(prefixed.into_iter().map(|(_, unit)| unit));
    readings
}

/// 10^exponent for a prefix, the x87 scaling Excel's number reader applies (one factor per
/// hexadecimal digit of the exponent): the nearest double for every exponent up to 10^+-144 but
/// 10^126, which is one unit above it (sweep280, Excel 16.0.20625: CONVERT(1,"Ym3","am3") is
/// 1.0000000000000001E+126, and the 210 other prefix pairs from 10^+-40 to 10^+-144 are the nearest
/// doubles, as this gives).
fn convert_decimal_power10(exponent: i32) -> f64 {
    crate::ported::excel_numeric::excel_x87_decimal_scale(1.0, exponent)
}

/// The temperature scales (C, F, K, Rank, Reau; "cel", "fah" and "kel" spell the first three). Each
/// ordered pair is its own conversion formula as it is usually written, with the factors 1.8 and 0.8
/// and the offsets 32, 273.15 and 459.67: through Celsius where the two scales share neither zero nor
/// degree (F to K is (v - 32) / 1.8 + 273.15), directly where they share one (F and Rank by 459.67,
/// K and Rank by 1.8), and F with Reaumur as (v - 32) x 0.8 / 1.8 and v x 1.8 / 0.8 + 32. Every
/// operation is an x87 operation followed by a binary64 store. Found by searching operation chains
/// against 7,500 Touchstone calls (300 random numbers per ordered pair; ~/codex-runs/fc3/probes/temp.json,
/// tfit.py), all matched; sweep280 whole r4 cv1 (Excel 16.0.20625): CONVERT(9.99999999999999E+307,"F","Reau")
/// 4.44444444444444E+307 and (..,"Reau","F") #NUM!, as these orders give.
fn convert_temperature(value: f64, from: &str, to: &str) -> Option<f64> {
    let short = |unit| match unit {
        "cel" => "C",
        "fah" => "F",
        "kel" => "K",
        other => other,
    };
    let (from, to) = (short(from), short(to));
    let v = value;
    Some(match (from, to) {
        (left, right) if left == right && matches!(left, "K" | "C" | "F" | "Rank" | "Reau") => v,
        ("C", "F") => excel_x87_add(excel_x87_mul(v, 1.8), 32.0),
        ("C", "K") => excel_x87_add(v, 273.15),
        ("C", "Rank") => excel_x87_mul(excel_x87_add(v, 273.15), 1.8),
        ("C", "Reau") => excel_x87_mul(v, 0.8),
        ("F", "C") => excel_x87_div(excel_x87_sub(v, 32.0), 1.8),
        ("F", "K") => excel_x87_add(excel_x87_div(excel_x87_sub(v, 32.0), 1.8), 273.15),
        ("F", "Rank") => excel_x87_add(v, 459.67),
        ("F", "Reau") => excel_x87_div(excel_x87_mul(excel_x87_sub(v, 32.0), 0.8), 1.8),
        ("K", "C") => excel_x87_sub(v, 273.15),
        ("K", "F") => excel_x87_add(excel_x87_mul(excel_x87_sub(v, 273.15), 1.8), 32.0),
        ("K", "Rank") => excel_x87_mul(v, 1.8),
        ("K", "Reau") => excel_x87_mul(excel_x87_sub(v, 273.15), 0.8),
        ("Rank", "C") => excel_x87_sub(excel_x87_div(v, 1.8), 273.15),
        ("Rank", "F") => excel_x87_sub(v, 459.67),
        ("Rank", "K") => excel_x87_div(v, 1.8),
        ("Rank", "Reau") => excel_x87_mul(excel_x87_sub(excel_x87_div(v, 1.8), 273.15), 0.8),
        ("Reau", "C") => excel_x87_div(v, 0.8),
        ("Reau", "F") => excel_x87_add(excel_x87_div(excel_x87_mul(v, 1.8), 0.8), 32.0),
        ("Reau", "K") => excel_x87_add(excel_x87_div(v, 0.8), 273.15),
        ("Reau", "Rank") => excel_x87_mul(excel_x87_add(excel_x87_div(v, 0.8), 273.15), 1.8),
        _ => return None,
    })
}

/// The kelvin unit of a prefixed kelvin ("kK" is "K" with exponent 3), or the unit itself with 0.
fn convert_prefixed_kelvin(unit: &str) -> (&str, i32) {
    for base in ["kel", "K"] {
        if let Some(prefix) = unit.strip_suffix(base)
            && let Some((exponent, 0)) = convert_any_prefix(prefix, false)
        {
            return (base, exponent);
        }
    }
    (unit, 0)
}

/// Whether a temperature conversion does no arithmetic: the same scale on both sides, kelvin
/// aside, which its prefix scales. Excel leaves both its overflow NaN and a subnormal input
/// unchanged on these pairs (sweep280, Excel 16.0.20625, G2 = ROUND(2^1023*(2-2^-52),-307):
/// CONVERT(G2,"C","C"), (G2,"cel","C") and (G2,"Rank","Rank") are G2, while (G2,"K","K") and
/// (G2,"K","kel") are #NUM!; B11-arrays, B5 = 2^-1022*(1+2^-2)-2^-1022: CONVERT(B5,"C","C") is
/// 5.562684646268003e-309).
fn is_identity_temperature(from: &str, to: &str) -> bool {
    let short = |unit| match unit {
        "cel" => "C",
        "fah" => "F",
        other => other,
    };
    let from = short(from);
    from == short(to) && matches!(from, "C" | "F" | "Rank" | "Reau")
}

pub fn convert_kernel(
    number: f64,
    from_unit: &str,
    to_unit: &str,
) -> Result<f64, WorksheetErrorCode> {
    convert_value(number, from_unit, to_unit)
}

/// A unit is the text as given: a space or tab before or after it is no unit (sweep280, Excel
/// 16.0.20625: CONVERT(1, "m ", "m") and CONVERT(1, " C", "F") are #N/A).
fn convert_value(number: f64, from: &str, to: &str) -> Result<f64, WorksheetErrorCode> {
    // A stored subnormal product or quotient is +0 (NUM.SUBNORMAL.PRODUCT-ORDER inside the
    // kernel): Excel 16.0.20625 gives CONVERT(1e-300, "eV", "eV") 0, its product 1.6e-312 flushed
    // before the division (lane fzb1, designed set 11 convert/pairs-energy, 4 rows confirmed alone),
    // CONVERT(1E-305, "mK", "K") and CONVERT(1E-305, "mK", "uK") 0, the kelvin prefix's product
    // 1e-308 flushed (sweep280).
    let flush = |value: f64| if value.is_subnormal() { 0.0 } else { value };
    // Excel's overflow number, a NaN, survives only a conversion that does no arithmetic; any other
    // conversion of it is #NUM!, after the units' own errors (sweep280, Excel 16.0.20625, G2 =
    // ROUND(2^1023*(2-2^-52),-307): CONVERT(G2,"C","C"), (G2,"cel","C") and (G2,"Rank","Rank") are
    // G2, (G2,"K","K"), (G2,"K","kel"), (G2,"m","m") and (G2,"C","F") #NUM!, (G2,"kC","kC") #N/A).
    if number.is_nan() {
        convert_value(1.0, from, to)?;
        return if is_identity_temperature(from, to) { Ok(number) } else { Err(WorksheetErrorCode::Num) };
    }
    // A same-scale temperature conversion that does no arithmetic returns a subnormal unchanged too
    // (B11-arrays: CONVERT(B5,"C","C") is 5.562684646268003e-309); every arithmetic path flushes
    // subnormal results to +0.
    if is_identity_temperature(from, to) {
        return Ok(number);
    }
    if let Some(converted) = convert_temperature(number, from, to) {
        return Ok(flush(converted));
    }
    // Only the kelvin takes a prefix among the temperature scales: the prefix scales the number before
    // the conversion and divides the result after it, but a conversion to Rankine and any conversion
    // with Reaumur take the number and give the result as they are, without the prefix (Excel 20625,
    // 209 Touchstone calls with kK, mK and MK; sweep280 whole r4 cv1, 39 calls: CONVERT(100,"kK","Rank")
    // 180 and (100,"Rank","kK") 0.0555..., (100,"kK","Reau") -138.52 and (100,"Reau","kK") 398.15, with
    // C, F, K and the spelled scales the prefix applies both ways).
    let (from_k, from_exp) = convert_prefixed_kelvin(from);
    let (to_k, to_exp) = convert_prefixed_kelvin(to);
    if from_exp != 0 || to_exp != 0 {
        let to_short = match to_k {
            "kel" => "K",
            other => other,
        };
        let from_short = match from_k {
            "kel" => "K",
            "cel" => "C",
            "fah" => "F",
            other => other,
        };
        let from_exp = if matches!(to_short, "Rank" | "Reau") { 0 } else { from_exp };
        let to_exp = if from_short == "Reau" { 0 } else { to_exp };
        let scaled = if from_exp != 0 {
            flush(excel_x87_mul(number, convert_decimal_power10(from_exp)))
        } else {
            number
        };
        if let Some(kelvin) = convert_temperature(scaled, from_k, to_k) {
            return Ok(flush(if to_exp != 0 {
                excel_x87_div(kelvin, convert_decimal_power10(to_exp))
            } else {
                kelvin
            }));
        }
    }
    // The first reading of each unit that puts both in one category.
    let (from, to) = {
        let (from_readings, to_readings) = (convert_linear_readings(from), convert_linear_readings(to));
        from_readings
            .iter()
            .find_map(|f| to_readings.iter().find(|t| t.category == f.category).map(|t| (*f, *t)))
            .ok_or(WorksheetErrorCode::NA)?
    };
    // Frozen W109 G4-05 graph, selected before and exact on the disjoint
    // 10,418-row publication check. Every arithmetic site is an x87 PC64 op
    // followed by a binary64 store; prefix scaling is a separate final site.
    let product = flush(excel_x87_mul(number, from.factor_to_base));
    // A product past binary64 is no overflow in Excel 20625 (CONVERT(5e307, "ell", "yd") is
    // 6.25e307, CONVERT(5e307, "in^2", "in^2") is 5e307): the division comes first then, which
    // gave the same bits as the extended-precision chain in all 9 such calls probed.
    let core = flush(if product.is_infinite() {
        excel_x87_mul(flush(excel_x87_div(number, to.factor_to_base)), from.factor_to_base)
    } else {
        excel_x87_div(product, to.factor_to_base)
    });
    Ok(flush(excel_x87_mul(core, convert_prefix_factor(from, to))))
}

/// The factor the two prefixes give. A prefix is a power of ten or a power of two, and a unit without
/// one is 10^0. Two powers of ten are one power of ten, of the difference of their exponents
/// (CONVERT(1,"Ym3","am3") is 10^126 as the x87 scaling gives it, not 10^72 / 10^-54). A binary prefix
/// on either side keeps the prefixes as two stored values, the source's divided by the target's
/// (Excel 16.0.20625, dc-fbf74, all 1,184 two-information-unit calls: "Yibit" to "ybit" is
/// 2^80 / 1E-24 stored, one unit above 2^80 * 10^24; sweep280 whole: CONVERT(1.3,"Ybit","kibit"),
/// (1.3,"ybit","kibit") and (1.3,"Yibit","ybit") bit for bit). The factor is stored before it scales
/// the conversion, so a power of two never meets a product past binary64 (CONVERT(1E+300, "Ybit",
/// "Yibit") is 1e324 / 2^80, 8.271806125530278E+299).
fn convert_prefix_factor(from: LinearUnit, to: LinearUnit) -> f64 {
    if from.binary_exponent == 0 && to.binary_exponent == 0 {
        return convert_decimal_power10(from.prefix_exponent - to.prefix_exponent);
    }
    // A unit's prefix is one kind: a binary one leaves the decimal exponent 0, and the reverse.
    let value = |unit: LinearUnit| convert_decimal_power10(unit.prefix_exponent) * 2.0_f64.powi(unit.binary_exponent);
    excel_x87_div(value(from), value(to))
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

    /// A binary information prefix on the source unit against a decimal prefix of 10^18 or more
    /// (dc-fbf74, Excel 16.0.20625: the 10 of 1,290 information calls that were 1 ulp off, all of the
    /// 1,184 two-information-unit rows now match): Excel multiplies by the reciprocal of the opposite
    /// power of ten, `RN53(RN64(1 / 10^-e))`, not by the literal `10^e`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binary_information_prefix_against_a_large_decimal_prefix_uses_the_reciprocal_factor() {
        let rows: [(&str, &str, u64, u64); 10] = [
            ("Gibit", "Ybit", 0xbf7c92389127d97e, 0xbc61452cdfa2dafa),
            ("Yibyte", "ybyte", 0x4011c5c41e0e6100, 0x4a0d66f4e3375bd8),
            ("Mibit", "abyte", 0x40aecf10a9416526, 0x457ab8f04013172f),
            ("Gibit", "abyte", 0xc0a9e386e74c50cb, 0xc61674769b6302ed),
            ("Mibyte", "Ybyte", 0x3f5eede5e861589f, 0x3ba2b21361cfc42e),
            ("Eibit", "zbyte", 0x3f76022be81e415a, 0x4762a45432c98f1f),
            ("Yibit", "Ybit", 0x3fedb8dbd885dfee, 0x3ff1f745ddb163c0),
            ("Gibyte", "zbyte", 0xbe9210505c9f531b, 0xc4ce99e479f6ee78),
            ("kibit", "zbyte", 0xbf7be6c857aac789, 0xc447a22c146ffe1a),
            ("kibyte", "zbit", 0xc0884ee435368ca4, 0xc5b496fe7ba7373c),
        ];
        for (from, to, x, excel) in rows {
            let got = convert_kernel(f64::from_bits(x), from, to).unwrap().to_bits();
            assert_eq!(got, excel, "CONVERT({x:#018x}, {from}, {to})");
        }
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
    fn convert_flushes_a_subnormal_product_before_the_division() {
        // Excel 16.0.20625 (lane fzb1, designed set 11 batch convert/pairs-energy, build
        // e910dff31, each confirmed alone): 1e-300 times the electron-volt factor is subnormal and
        // Excel answers 0, also for the same unit on both sides (dc-hlpbw).
        for (from, to) in [("eV", "eV"), ("eV", "ev"), ("ev", "eV"), ("ev", "ev")] {
            assert_eq!(convert_kernel(1e-300, from, to).map(f64::to_bits), Ok(0), "{from}->{to}");
        }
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

    /// Half a surrogate pair, read as U+FFFD, is a character no unit name holds (Excel 16.0.20625,
    /// sweep280 B04: CONVERT(1,MIDB(UNICHAR(128512),1,1),"m") is #N/A).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn convert_half_surrogate_unit_is_no_unit() {
        assert_eq!(convert_kernel(1.0, "\u{FFFD}", "m"), Err(WorksheetErrorCode::NA));
        assert_eq!(convert_kernel(1.0, "m", "\u{FFFD}"), Err(WorksheetErrorCode::NA));
        assert_eq!(convert_kernel(1.0, "k\u{FFFD}", "m"), Err(WorksheetErrorCode::NA));
    }

    /// A same-scale temperature conversion other than kelvin performs no arithmetic, so Excel
    /// returns a subnormal input unchanged (B11-arrays: CONVERT(B5,"C","C") is
    /// 5.562684646268003e-309); arithmetic paths flush subnormal results to +0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn convert_preserves_subnormal_only_on_identity_temperature_scales() {
        let sub = 5.562684646268003e-309_f64;
        let min_normal = 2.2250738585072014e-308_f64;
        assert!(sub.is_subnormal());
        for (from, to) in [
            ("C", "C"),
            ("cel", "C"),
            ("C", "cel"),
            ("F", "F"),
            ("fah", "F"),
            ("Rank", "Rank"),
            ("Reau", "Reau"),
        ] {
            assert_eq!(convert_kernel(sub, from, to).map(f64::to_bits), Ok(sub.to_bits()), "{from}->{to}");
        }
        for (x, from, to) in [
            (sub, "K", "K"),
            (sub, "K", "kel"),
            (sub, "m", "m"),
            (1e-305, "mK", "K"),
            (1e-307, "m", "km"),
            (min_normal, "C", "Reau"),
            (min_normal, "Rank", "K"),
        ] {
            assert_eq!(convert_kernel(x, from, to).map(f64::to_bits), Ok(0), "{x} {from}->{to}");
        }
        assert!(convert_kernel(f64::NAN, "C", "C").unwrap().is_nan());
        assert_eq!(convert_kernel(f64::NAN, "K", "K"), Err(WorksheetErrorCode::Num));
        assert_eq!(convert_kernel(f64::NAN, "kC", "kC"), Err(WorksheetErrorCode::NA));
    }
}
