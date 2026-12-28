//! The Hebrew, Persian and lunisolar calendars of packed calendar numbers 8, 22 and 14, 15, 17 to 19.
//!
//! Hebrew and Persian follow the published algorithms of Dershowitz and Reingold, Calendrical
//! Calculations (3rd edition, 2008): the arithmetic Hebrew calendar, and the astronomical Persian
//! calendar, whose year begins on the day whose apparent noon falls after the vernal equinox.
//! Excel takes that noon at the meridian of Iran Standard Time (UTC+3:30, 52.5 degrees east), not
//! at Tehran's own longitude (Excel 16.0.20625, 2026-12-19, sweep280 text/r11 nz1..nz7: all 555
//! new years asked from 1900 to 9999 agree; 51.42 degrees misses 12 of them, and the meridians that
//! fit them all lie between about 52.36 and 52.52 degrees).
//!
//! The lunisolar calendars read their months from two tables, read through TEXT from Excel for the
//! lunar years 1960 to 2050 (sweep280 text/r11 ls2..ls7, r12 ld1). The China-time table is the
//! Chinese calendar: the Hong Kong Observatory's published conversion tables give the same 61
//! month starts for 1966, 1985, 2023, 2033 and 2049. Both tables repeat outside their years, the
//! Hebrew one every 654 years and the lunisolar ones every 91.

use calc_value::SameBits as _;

/// The Rata Die of the Gregorian date (day 1 is 1 January of year 1).
fn gregorian_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn fixed_from_gregorian(year: i64, month: i64, day: i64) -> i64 {
    let before = year - 1;
    365 * before + before.div_euclid(4) - before.div_euclid(100) + before.div_euclid(400) + (367 * month - 362).div_euclid(12)
        + if month <= 2 {
            0
        } else if gregorian_leap_year(year) {
            -1
        } else {
            -2
        }
        + day
}

fn gregorian_year(fixed: i64) -> i64 {
    let days = fixed - 1;
    let (cycles, days) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let (centuries, days) = (days / 36_524, days % 36_524);
    let (quads, days) = (days / 1_461, days % 1_461);
    let years = days / 365;
    let year = 400 * cycles + 100 * centuries + 4 * quads + years;
    if centuries == 4 || years == 4 { year } else { year + 1 }
}

// --- Hebrew ---------------------------------------------------------------------------------

const HEBREW_EPOCH: i64 = -1_373_427;

/// Excel's Hebrew calendar is a table of the Gregorian years 1585 to 2238: the Hebrew date of each
/// 1 January, and from it the days of the year are counted through the months of the Hebrew year
/// that holds it and of the next. The table is the arithmetic calendar. A later Gregorian year reads
/// the entry of the year 654, 1308, ... years earlier and adds as many years to the Hebrew year, so
/// that the Hebrew years from 5999 on repeat the months of 5345 to 5998; past the table a 29
/// February is counted in every fourth year (Excel 16.0.20625, 2026-12-19, sweep280 text/r12
/// hj1..hj4: 1 January, 15 September and 31 December of every year from 2230 to 9999 agree;
/// hq1: 2300-02-28 is 13 Adar 6060 and 2300-03-01 15 Adar, while 2100 and 2200 count no 29
/// February). The year that begins in the autumn of 2238 takes its months from the entry after
/// 2238, which is 1585's: 5999 has the 29-day Heshvan and Kislev of 5345, and 8 November 2238 is
/// 1 Kislev.
const HEBREW_TABLE_LAST: i64 = 2238;
const HEBREW_TABLE_YEARS: i64 = 654;
const HEBREW_YEAR_OF_JANUARY: i64 = 3760;

pub(super) fn hebrew_leap_year(year: i64) -> bool {
    (7 * year + 1).rem_euclid(19) < 7
}

fn hebrew_elapsed_days(year: i64) -> i64 {
    let months = (235 * year - 234).div_euclid(19);
    let parts = 12_084 + 13_753 * months;
    let days = 29 * months + parts.div_euclid(25_920);
    if (3 * (days + 1)).rem_euclid(7) < 3 { days + 1 } else { days }
}

fn hebrew_new_year(year: i64) -> i64 {
    let (previous, this, next) = (hebrew_elapsed_days(year - 1), hebrew_elapsed_days(year), hebrew_elapsed_days(year + 1));
    let correction = if next - this == 356 {
        2
    } else if this - previous == 382 {
        1
    } else {
        0
    };
    HEBREW_EPOCH + this + correction
}

/// How many table lengths a Gregorian year lies past the table.
fn hebrew_table_laps(gregorian_year: i64) -> i64 {
    (gregorian_year - HEBREW_TABLE_LAST + HEBREW_TABLE_YEARS - 1).div_euclid(HEBREW_TABLE_YEARS).max(0)
}

/// The Hebrew year whose months Excel's Hebrew year repeats (5345 to 5998 for 5999 on).
pub(super) fn hebrew_source_year(year: i64) -> i64 {
    year - HEBREW_TABLE_YEARS * hebrew_table_laps(year - HEBREW_YEAR_OF_JANUARY)
}

/// Excel writes no month name of its Hebrew lists in a Hebrew year from 8263 on, and none in Hebrew
/// in a year that is a whole thousand; the numbers and the weekday names stand (sweep280 text/r12
/// hq5..hq7: 15 January of every year from 2230 to 9999 under [$-8040D], [$-80409] and [$-80401],
/// and hq6: the whole of 6000, from 24 September 2239, and of 8263, from 30 September 4502). The
/// host's names, which an LCID Excel does not know writes, stand in those years too (text/r13
/// hv1: January in 8263 and April in 13760 under [$-80000], [$-81234], [$-80CEB], [$-87FFF]).
pub(super) fn hebrew_month_named(year: i64, hebrew_language: bool) -> bool {
    year < 8_263 && !(hebrew_language && year % 1_000 == 0)
}

/// The arithmetic calendar's year, month counted from Tishrei (1 to 13 in a leap year) and day.
fn arithmetic_hebrew(fixed: i64) -> (i64, i64, i64) {
    let mut year = (fixed - HEBREW_EPOCH) * 98_496 / 35_975_351 + 1;
    while hebrew_new_year(year) > fixed {
        year -= 1;
    }
    while hebrew_new_year(year + 1) <= fixed {
        year += 1;
    }
    let length = hebrew_new_year(year + 1) - hebrew_new_year(year);
    // A complete year (355 or 385 days) has a 30-day Heshvan, a deficient one (353 or 383) a 29-day
    // Kislev; a leap year has Adar I (30 days) before Adar.
    let heshvan = if length % 10 == 5 { 30 } else { 29 };
    let kislev = if length % 10 == 3 { 29 } else { 30 };
    let leap: &[i64] = &[30, heshvan, kislev, 29, 30, 30, 29, 30, 29, 30, 29, 30, 29];
    let common: &[i64] = &[30, heshvan, kislev, 29, 30, 29, 30, 29, 30, 29, 30, 29];
    let lengths = if hebrew_leap_year(year) { leap } else { common };
    let mut day = fixed - hebrew_new_year(year);
    for (month, &days) in (1..).zip(lengths) {
        if day < days {
            return (year, month, day + 1);
        }
        day -= days;
    }
    unreachable!("the months of a Hebrew year fill it")
}

/// Excel's Hebrew year, month counted from Tishrei and day of a Rata Die.
pub(super) fn hebrew(fixed: i64) -> (i64, i64, i64) {
    let year = gregorian_year(fixed);
    let laps = hebrew_table_laps(year);
    let mut day_of_year = fixed - fixed_from_gregorian(year, 1, 1);
    if laps > 0 && year % 4 == 0 && !gregorian_leap_year(year) && day_of_year >= 59 {
        day_of_year += 1;
    }
    let table_year = year - laps * HEBREW_TABLE_YEARS;
    let counted = fixed_from_gregorian(table_year, 1, 1) + day_of_year;
    let january_year = table_year + HEBREW_YEAR_OF_JANUARY;
    let autumn = hebrew_new_year(january_year + 1);
    let shift = laps * HEBREW_TABLE_YEARS;
    if counted < autumn {
        let (hebrew_year, month, day) = arithmetic_hebrew(counted);
        return (hebrew_year + shift, month, day);
    }
    let source = hebrew_source_year(january_year + 1);
    let (_, month, day) = arithmetic_hebrew(hebrew_new_year(source) + counted - autumn);
    (january_year + 1 + shift, month, day)
}

// --- Persian (astronomical) -----------------------------------------------------------------

const MEAN_TROPICAL_YEAR: f64 = 365.242_189;
const PERSIAN_EPOCH: i64 = 226_896;
const J2000: f64 = 730_120.5;
const IRAN_STANDARD_MERIDIAN: f64 = 52.5;

// Not the system's functions: at a new year close to noon their last bits could move a date.
fn sin_degrees(x: f64) -> f64 {
    libm::sin(x.to_radians())
}

fn cos_degrees(x: f64) -> f64 {
    libm::cos(x.to_radians())
}

fn poly(x: f64, coefficients: &[f64]) -> f64 {
    coefficients.iter().rev().fold(0.0, |sum, &c| sum * x + c)
}

fn ephemeris_correction(moment: f64) -> f64 {
    let year = gregorian_year(moment.floor() as i64);
    let c = (fixed_from_gregorian(year, 7, 1) - fixed_from_gregorian(1900, 1, 1)) as f64 / 36_525.0;
    match year {
        1988..=2019 => (year - 1933) as f64 / 86_400.0,
        1900..=1987 => poly(c, &[-0.00002, 0.000297, 0.025184, -0.181133, 0.553040, -0.861938, 0.677066, -0.212591]),
        1800..=1899 => poly(
            c,
            &[-0.000009, 0.003844, 0.083563, 0.865736, 4.867575, 15.845535, 31.332267, 38.291999, 28.316289, 11.636204, 2.043794],
        ),
        _ => {
            let x = 0.5 + (fixed_from_gregorian(year, 1, 1) - fixed_from_gregorian(1810, 1, 1)) as f64;
            (x * x / 41_048_480.0 - 15.0) / 86_400.0
        }
    }
}

fn julian_centuries(moment: f64) -> f64 {
    (moment + ephemeris_correction(moment) - J2000) / 36_525.0
}

#[rustfmt::skip]
const SOLAR_TERMS: [(f64, f64, f64); 49] = [
    (403_406.0, 270.54861, 0.9287892), (195_207.0, 340.19128, 35_999.1376958), (119_433.0, 63.91854, 35_999.4089666),
    (112_392.0, 331.26220, 35_998.7287385), (3_891.0, 317.843, 71_998.20261), (2_819.0, 86.631, 71_998.4403),
    (1_721.0, 240.052, 36_000.35726), (660.0, 310.26, 71_997.4812), (350.0, 247.23, 32_964.4678),
    (334.0, 260.87, -19.4410), (314.0, 297.82, 445_267.1117), (268.0, 343.14, 45_036.8840),
    (242.0, 166.79, 3.1008), (234.0, 81.53, 22_518.4434), (158.0, 3.50, -19.9739),
    (132.0, 132.75, 65_928.9345), (129.0, 182.95, 9_038.0293), (114.0, 162.03, 3_034.7684),
    (99.0, 29.8, 33_718.148), (93.0, 266.4, 3_034.448), (86.0, 249.2, -2_280.773),
    (78.0, 157.6, 29_929.992), (72.0, 257.8, 31_556.493), (68.0, 185.1, 149.588),
    (64.0, 69.9, 9_037.750), (46.0, 8.0, 107_997.405), (38.0, 197.1, -4_444.176),
    (37.0, 250.4, 151.771), (32.0, 65.3, 67_555.316), (29.0, 162.7, 31_556.080),
    (28.0, 341.5, -4_561.540), (27.0, 291.6, 107_996.706), (27.0, 98.5, 1_221.655),
    (25.0, 146.7, 62_894.167), (24.0, 110.0, 31_437.369), (21.0, 5.2, 14_578.298),
    (21.0, 342.6, -31_931.757), (20.0, 230.9, 34_777.243), (18.0, 256.1, 1_221.999),
    (17.0, 45.3, 62_894.511), (14.0, 242.9, -4_442.039), (13.0, 115.2, 107_997.909),
    (13.0, 151.8, 119.066), (13.0, 285.3, 16_859.071), (12.0, 53.3, -4.578),
    (10.0, 126.6, 26_895.292), (10.0, 205.7, -39.127), (10.0, 85.9, 12_297.536),
    (10.0, 146.1, 90_073.778),
];

fn solar_longitude(moment: f64) -> f64 {
    let c = julian_centuries(moment);
    let series: f64 = SOLAR_TERMS.iter().map(|&(x, y, z)| x * sin_degrees(y + z * c)).sum();
    let longitude = 282.7771834 + 36_000.76953744 * c + 0.000005729577951308232 * series;
    let aberration = 0.0000974 * cos_degrees(177.63 + 35_999.01848 * c) - 0.005575;
    let nutation = -0.004778 * sin_degrees(poly(c, &[124.90, -1_934.134, 0.002063]))
        - 0.0003667 * sin_degrees(poly(c, &[201.11, 72_001.5377, 0.00057]));
    (longitude + aberration + nutation).rem_euclid(360.0)
}

fn equation_of_time(moment: f64) -> f64 {
    let c = julian_centuries(moment);
    let longitude = poly(c, &[280.46645, 36_000.76983, 0.0003032]);
    let anomaly = poly(c, &[357.52910, 35_999.05030, -0.0001559, -0.00000048]);
    let eccentricity = poly(c, &[0.016708617, -0.000042037, -0.0000001236]);
    let obliquity = 23.0 + 26.0 / 60.0 + 21.448 / 3_600.0 + poly(c, &[0.0, -46.8150 / 3_600.0, -0.00059 / 3_600.0, 0.001813 / 3_600.0]);
    let y = libm::tan((obliquity / 2.0).to_radians()).whole_power(2);
    let equation = (y * sin_degrees(2.0 * longitude) - 2.0 * eccentricity * sin_degrees(anomaly)
        + 4.0 * eccentricity * y * sin_degrees(anomaly) * cos_degrees(2.0 * longitude)
        - 0.5 * y * y * sin_degrees(4.0 * longitude)
        - 1.25 * eccentricity * eccentricity * sin_degrees(2.0 * anomaly))
        / std::f64::consts::TAU;
    equation.signum() * equation.abs().smaller(0.5)
}

/// Apparent noon of a day at the meridian of Iran Standard Time, as a universal moment.
fn persian_noon(fixed: i64) -> f64 {
    let local = fixed as f64 + 0.5;
    let offset = IRAN_STANDARD_MERIDIAN / 360.0;
    local - equation_of_time(local - offset) - offset
}

fn persian_new_year_on_or_before(fixed: i64) -> i64 {
    let noon = persian_noon(fixed);
    let rate = MEAN_TROPICAL_YEAR / 360.0;
    let tau = noon - rate * solar_longitude(noon);
    let delta = (solar_longitude(tau) + 180.0).rem_euclid(360.0) - 180.0;
    let mut day = noon.smaller(tau - rate * delta).floor() as i64 - 1;
    while solar_longitude(persian_noon(day)) > 2.0 {
        day += 1;
    }
    day
}

/// The astronomical Persian year, month and day of a Rata Die.
pub(super) fn persian(fixed: i64) -> (i64, i64, i64) {
    let new_year = persian_new_year_on_or_before(fixed);
    let year = ((new_year - PERSIAN_EPOCH) as f64 / MEAN_TROPICAL_YEAR).round() as i64 + 1;
    let day_of_year = fixed - new_year;
    // Six months of 31 days, five of 30, and the last until the next new year.
    let (month, day) = if day_of_year < 186 {
        (day_of_year / 31 + 1, day_of_year % 31 + 1)
    } else {
        ((day_of_year - 186) / 30 + 7, (day_of_year - 186) % 30 + 1)
    };
    (year, month, day)
}

// --- Lunisolar ------------------------------------------------------------------------------

const FIRST_LUNAR_YEAR: i64 = 1960;

// Each entry gives the Excel 1900 serial of the lunar year's first day and a bit for each 30-day
// month, starting with the first month in the least significant bit; a month past the year's 12 or
// 13 has 29 days. The calendars 15 and 17 take their new moons at China's time (UTC+8), 14, 18 and
// 19 at Japan's and Korea's (UTC+9): 36 months of 1960 to 2049 begin a day later there (sweep280
// text/r11 ls5..ls7), the new year of 1966 among them (21 January in China, 22 January in Japan).
// Lunar 2050 is read from Gregorian 2050 (text/r12 ld1); its 13th month is seen only up to the
// seam, 15 days, and is given the published 29.
#[rustfmt::skip]
const CHINA_TIME: [(u16, u16); 91] = [
    // 1960
    (21943, 0x0ab5),
    (22327, 0x0ad5),
    (22682, 0x06d2),
    (23036, 0x0ea5),
    (23420, 0x0ea5),
    (23775, 0x064a),
    (24128, 0x0c97),
    (24512, 0x0a9b),
    (24867, 0x155a),
    (25251, 0x056a),
    // 1970
    (25605, 0x0b69),
    (25960, 0x1752),
    (26344, 0x0b52),
    (26698, 0x0b25),
    (27052, 0x164b),
    (27436, 0x0a4b),
    (27790, 0x14ab),
    (28174, 0x02ad),
    (28528, 0x056d),
    (28883, 0x0b69),
    // 1980
    (29267, 0x0da9),
    (29622, 0x0d92),
    (29976, 0x1d25),
    (30360, 0x0d25),
    (30714, 0x1a4d),
    (31098, 0x0a56),
    (31452, 0x02b6),
    (31806, 0x05b5),
    (32190, 0x06d5),
    (32545, 0x0ec9),
    // 1990
    (32900, 0x1e92),
    (33284, 0x0e92),
    (33638, 0x0d26),
    (33992, 0x0a56),
    (34375, 0x0a57),
    (34730, 0x14d6),
    (35114, 0x035a),
    (35468, 0x06d5),
    (35823, 0x16c9),
    (36207, 0x0749),
    // 2000
    (36561, 0x0693),
    (36915, 0x152b),
    (37299, 0x052b),
    (37653, 0x0a5b),
    (38008, 0x155a),
    (38392, 0x056a),
    (38746, 0x1b55),
    (39131, 0x0ba4),
    (39485, 0x0b49),
    (39839, 0x1a93),
    // 2010
    (40223, 0x0a95),
    (40577, 0x052d),
    (40931, 0x0aad),
    (41315, 0x0ab5),
    (41670, 0x15aa),
    (42054, 0x05d2),
    (42408, 0x0da5),
    (42763, 0x1d4a),
    (43147, 0x0d4a),
    (43501, 0x0c95),
    // 2020
    (43855, 0x152e),
    (44239, 0x0556),
    (44593, 0x0ab5),
    (44948, 0x15b2),
    (45332, 0x06d2),
    (45686, 0x0ea5),
    (46070, 0x0725),
    (46424, 0x064b),
    (46778, 0x0c97),
    (47162, 0x0cab),
    // 2030
    (47517, 0x055a),
    (47871, 0x0ad6),
    (48255, 0x0b69),
    (48610, 0x1752),
    (48994, 0x0b52),
    (49348, 0x0b25),
    (49702, 0x1a4b),
    (50086, 0x0a4b),
    (50440, 0x04ab),
    (50794, 0x055b),
    // 2040
    (51178, 0x05ad),
    (51533, 0x0b6a),
    (51888, 0x1b52),
    (52272, 0x0d92),
    (52626, 0x1d25),
    (53010, 0x0d25),
    (53364, 0x0a55),
    (53718, 0x14ad),
    (54102, 0x04b6),
    (54456, 0x05b5),
    // 2050
    (54811, 0x0daa),
];
#[rustfmt::skip]
const JAPAN_TIME: [(u16, u16); 91] = [
    // 1960
    (21943, 0x0ab5),
    (22327, 0x0ad5),
    (22682, 0x06d2),
    (23036, 0x0ea5),
    (23420, 0x0ea5),
    (23775, 0x0e4a),
    (24129, 0x0c96),
    (24512, 0x0a9b),
    (24867, 0x1556),
    (25251, 0x056a),
    // 1970
    (25605, 0x0b59),
    (25960, 0x1752),
    (26344, 0x0752),
    (26698, 0x0725),
    (27052, 0x164b),
    (27436, 0x0a4b),
    (27790, 0x12ab),
    (28174, 0x02ad),
    (28528, 0x056b),
    (28883, 0x0b69),
    // 1980
    (29267, 0x0da9),
    (29622, 0x0d92),
    (29976, 0x1b25),
    (30360, 0x0d25),
    (30714, 0x1a4d),
    (31098, 0x0a56),
    (31452, 0x02b6),
    (31806, 0x15ad),
    (32191, 0x06d4),
    (32545, 0x0da9),
    // 1990
    (32900, 0x1d92),
    (33284, 0x0e92),
    (33638, 0x0d26),
    (33992, 0x0a56),
    (34375, 0x0a57),
    (34730, 0x12b6),
    (35114, 0x0b5a),
    (35469, 0x06d4),
    (35823, 0x0ec9),
    (36207, 0x0749),
    // 2000
    (36561, 0x0693),
    (36915, 0x1527),
    (37299, 0x052b),
    (37653, 0x0a5b),
    (38008, 0x155a),
    (38392, 0x036a),
    (38746, 0x1b55),
    (39131, 0x0ba4),
    (39485, 0x0b49),
    (39839, 0x1a93),
    // 2010
    (40223, 0x0a95),
    (40577, 0x052d),
    (40931, 0x0a5d),
    (41315, 0x0aad),
    (41670, 0x15aa),
    (42054, 0x05d2),
    (42408, 0x0da5),
    (42763, 0x1d4a),
    (43147, 0x0d4a),
    (43501, 0x0a95),
    // 2020
    (43855, 0x152d),
    (44239, 0x0556),
    (44593, 0x0ab5),
    (44948, 0x15aa),
    (45332, 0x06d2),
    (45686, 0x0ea5),
    (46070, 0x0ea5),
    (46425, 0x0e4a),
    (46779, 0x0c96),
    (47162, 0x0c9b),
    // 2030
    (47517, 0x055a),
    (47871, 0x0ad5),
    (48255, 0x0b69),
    (48610, 0x1752),
    (48994, 0x0752),
    (49348, 0x0b25),
    (49702, 0x164b),
    (50086, 0x0a4b),
    (50440, 0x04ab),
    (50794, 0x055b),
    // 2040
    (51178, 0x056d),
    (51533, 0x0b69),
    (51888, 0x1b52),
    (52272, 0x0d92),
    (52626, 0x1d25),
    (53010, 0x0d25),
    (53364, 0x0a4d),
    (53718, 0x14ad),
    (54102, 0x02b6),
    (54456, 0x05b5),
    // 2050
    (54811, 0x0da9),
];
/// Excel's lunisolar calendars are a table of the Gregorian years 1960 to 2050. A Gregorian year
/// outside reads the entry 91k years away, as the Hebrew calendar reads its table, and its dates
/// keep their own year. A date before its entry's new year is counted on from the new year of the
/// entry before, through the real length of the Gregorian year before, and its year is that one;
/// a month past the entry's own months goes on (8289-02-12 is 8288-14-01 at Japan's time). Before
/// 1960's new year the entry before is the table's last, 2050, counted to 1 January within 2050
/// itself (343 days), under the Gregorian year's number: 1 January of 1960, 2051, 2233, ... is
/// always the 19th of month 12 (Excel 16.0.20625, 2026-12-19, sweep280 text/r12 ld1, lj1..lj3:
/// every 1 and 20 January from 1900 to 9999; text/r11 ls2..ls7).
const LUNAR_TABLE_YEARS: i64 = 91;

/// The lunar year, month (from 1, a leap month numbered after its month) and day of a Rata Die.
pub(super) fn lunisolar(fixed: i64, japan_time: bool) -> (i64, i64, i64) {
    let years = if japan_time { &JAPAN_TIME } else { &CHINA_TIME };
    // The entry's new year as a day of its own Gregorian year.
    let new_year = |index: usize| {
        let table_year = FIRST_LUNAR_YEAR + index as i64;
        693_594 + i64::from(years[index].0) - fixed_from_gregorian(table_year, 1, 1)
    };
    let year = gregorian_year(fixed);
    let january = fixed_from_gregorian(year, 1, 1);
    let day_of_year = fixed - january;
    let index = (year - FIRST_LUNAR_YEAR).rem_euclid(LUNAR_TABLE_YEARS) as usize;
    if day_of_year >= new_year(index) {
        let (month, day) = lunar_month_day(years[index].1, day_of_year - new_year(index));
        return (year, month, day);
    }
    let (previous, previous_year_days, lunar_year) = match index.checked_sub(1) {
        Some(previous) => (previous, january - fixed_from_gregorian(year - 1, 1, 1), year - 1),
        None => {
            let last = years.len() - 1;
            let last_year = FIRST_LUNAR_YEAR + last as i64;
            (last, fixed_from_gregorian(last_year + 1, 1, 1) - fixed_from_gregorian(last_year, 1, 1), year)
        }
    };
    let (month, day) = lunar_month_day(years[previous].1, day_of_year + previous_year_days - new_year(previous));
    (lunar_year, month, day)
}

fn lunar_month_day(long_months: u16, mut day: i64) -> (i64, i64) {
    let mut month = 1;
    loop {
        let length = 29 + i64::from(long_months.checked_shr(month as u32 - 1).unwrap_or(0) & 1);
        if day < length {
            return (month, day + 1);
        }
        day -= length;
        month += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rata_die_and_years_round_trip() {
        for (year, month, day, fixed) in [(1, 1, 1, 1), (1900, 1, 1, 693_596), (2000, 1, 1, 730_120), (2238, 11, 8, 817_359)] {
            assert_eq!(fixed_from_gregorian(year, month, day), fixed);
            assert_eq!(gregorian_year(fixed), year);
        }
        assert_eq!(gregorian_year(730_120 - 1), 1999);
    }
}
