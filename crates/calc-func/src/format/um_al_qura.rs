//! Month boundaries read through TEXT on Excel 16.0.20625.20142 (dc-zsn.4).
//! The packed calendar uses these dates from 1318 through 1500 AH and
//! falls back to tabular Hijri outside that interval.

const FIRST_YEAR: i64 = 1318;

// Each entry gives the first Excel 1900 serial of the year and a bit for
// each 30-day month, starting with Muharram in the least significant bit.
const YEARS: &[(u16, u16)] = &[
    // 1318 AH
    (  121, 0x2ea),
    (  475, 0x6e9),
    // 1320 AH
    (  830, 0xed2),
    ( 1185, 0xea4),
    ( 1539, 0xd4a),
    ( 1893, 0xa96),
    ( 2247, 0x536),
    ( 2601, 0xab5),
    ( 2956, 0xdaa),
    ( 3311, 0xba4),
    ( 3665, 0xb49),
    ( 4019, 0xa93),
    // 1330 AH
    ( 4373, 0x52b),
    ( 4727, 0xa57),
    ( 5082, 0x4b6),
    ( 5436, 0xab5),
    ( 5791, 0x5aa),
    ( 6145, 0xd55),
    ( 6500, 0xd2a),
    ( 6854, 0xa56),
    ( 7208, 0x4ae),
    ( 7562, 0x95d),
    // 1340 AH
    ( 7917, 0x2ec),
    ( 8271, 0x6d5),
    ( 8626, 0x6aa),
    ( 8980, 0x555),
    ( 9334, 0x4ab),
    ( 9688, 0x95b),
    (10043, 0x2ba),
    (10397, 0x575),
    (10752, 0xbb2),
    (11107, 0x764),
    // 1350 AH
    (11461, 0x749),
    (11815, 0x655),
    (12169, 0x2ab),
    (12523, 0x55b),
    (12878, 0xada),
    (13233, 0x6d4),
    (13587, 0xec9),
    (13942, 0xd92),
    (14296, 0xd25),
    (14650, 0xa4d),
    // 1360 AH
    (15004, 0x2ad),
    (15358, 0x56d),
    (15713, 0xb6a),
    (16068, 0xb52),
    (16422, 0xaa5),
    (16776, 0xa4b),
    (17130, 0x497),
    (17484, 0x937),
    (17839, 0x2b6),
    (18193, 0x575),
    // 1370 AH
    (18548, 0xd6a),
    (18903, 0xd52),
    (19257, 0xa96),
    (19611, 0x92d),
    (19965, 0x25d),
    (20319, 0x4dd),
    (20674, 0xada),
    (21029, 0x5d4),
    (21383, 0xda9),
    (21738, 0xd52),
    // 1380 AH
    (22092, 0xaaa),
    (22446, 0x4d6),
    (22800, 0x9b6),
    (23155, 0x374),
    (23509, 0x769),
    (23864, 0x752),
    (24218, 0x6a5),
    (24572, 0x54b),
    (24926, 0xaab),
    (25281, 0x55a),
    // 1390 AH
    (25635, 0xad5),
    (25990, 0xdd2),
    (26345, 0xda4),
    (26699, 0xd49),
    (27053, 0xa95),
    (27407, 0x52d),
    (27761, 0xa5d),
    (28116, 0x55a),
    (28470, 0xad5),
    (28825, 0x6aa),
    // 1400 AH
    (29179, 0x695),
    (29533, 0x52b),
    (29887, 0xa57),
    (30242, 0x4ae),
    (30596, 0x976),
    (30951, 0x56c),
    (31305, 0xb55),
    (31660, 0xaaa),
    (32014, 0xa55),
    (32368, 0x4ad),
    // 1410 AH
    (32722, 0x95d),
    (33077, 0x2da),
    (33431, 0x5d9),
    (33786, 0xdb2),
    (34141, 0xba4),
    (34495, 0xb4a),
    (34849, 0xa55),
    (35203, 0x2b5),
    (35557, 0x575),
    (35912, 0xb6a),
    // 1420 AH
    (36267, 0xbd2),
    (36622, 0xbc4),
    (36976, 0xb89),
    (37330, 0xa95),
    (37684, 0x52d),
    (38038, 0x5ad),
    (38393, 0xb6a),
    (38748, 0x6d4),
    (39102, 0xdc9),
    (39457, 0xd92),
    // 1430 AH
    (39811, 0xaa6),
    (40165, 0x956),
    (40519, 0x2ae),
    (40873, 0x56d),
    (41228, 0x36a),
    (41582, 0xb55),
    (41937, 0xaaa),
    (42291, 0x94d),
    (42645, 0x49d),
    (42999, 0x95d),
    // 1440 AH
    (43354, 0x2ba),
    (43708, 0x5b5),
    (44063, 0x5aa),
    (44417, 0xd55),
    (44772, 0xa9a),
    (45126, 0x92e),
    (45480, 0x26e),
    (45834, 0x55d),
    (46189, 0xada),
    (46544, 0x6d4),
    // 1450 AH
    (46898, 0x6a5),
    (47252, 0x555),
    (47606, 0x555),
    (47960, 0xd55),
    (48315, 0x555),
    (48669, 0xd55),
    (49024, 0x555),
    (49378, 0x555),
    (49732, 0xd55),
    (50087, 0x555),
    // 1460 AH
    (50441, 0x555),
    (50795, 0xd55),
    (51150, 0x555),
    (51504, 0x555),
    (51858, 0xd55),
    (52213, 0x555),
    (52567, 0xd55),
    (52922, 0x555),
    (53276, 0x555),
    (53630, 0xd55),
    // 1470 AH
    (53985, 0x555),
    (54339, 0x555),
    (54693, 0xd55),
    (55048, 0x555),
    (55402, 0x555),
    (55756, 0xd55),
    (56111, 0x555),
    (56465, 0xd55),
    (56820, 0x555),
    (57174, 0x555),
    // 1480 AH
    (57528, 0xd55),
    (57883, 0x555),
    (58237, 0x555),
    (58591, 0xd55),
    (58946, 0x555),
    (59300, 0xd55),
    (59655, 0x555),
    (60009, 0x555),
    (60363, 0xd55),
    (60718, 0x555),
    // 1490 AH
    (61072, 0x555),
    (61426, 0xd55),
    (61781, 0x555),
    (62135, 0x555),
    (62489, 0xd55),
    (62844, 0x555),
    (63198, 0xd55),
    (63553, 0x555),
    (63907, 0x555),
    (64261, 0xd55),
    // 1500 AH
    (64616, 0x555),
    (64970, 0x000), // End of the observed table.
];

pub(super) fn date(serial_1900: i64) -> Option<(i64, i64, i64)> {
    let serial = u16::try_from(serial_1900).ok()?;
    let next_year = YEARS.partition_point(|&(start, _)| start <= serial);
    if next_year == 0 || next_year == YEARS.len() {
        return None;
    }
    let year_index = next_year - 1;
    let (year_start, long_months) = YEARS[year_index];
    let mut day = serial - year_start;
    for month in 1..=12 {
        let length = 29 + ((long_months >> (month - 1)) & 1);
        if day < length {
            return Some((FIRST_YEAR + year_index as i64, month, i64::from(day) + 1));
        }
        day -= length;
    }
    unreachable!("year starts and month lengths describe the same calendar");
}
