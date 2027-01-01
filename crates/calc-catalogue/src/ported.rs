//! Function declaration fragments moved from CalcFunc. The executable kernels stay there.
use crate::{
    ArgumentDemand, ArgumentGroups, Availability, ContextFacility, EntryClass, EntryTraits,
    FunctionId, LegacyPlace, Notation, Parameter, ParameterClass, ResultForm, ThreeD,
    WorksheetDeclaration,
};

macro_rules! data_family {
    (code: $code:expr; $(
        $member:literal $spelling:literal ($min:literal, $max:literal)
        [$($class:ident $pname:literal $(@ $entry:ident)? $(~ $legacy:ident)? $(+ $lifts:ident)?),*]
        $(groups ($gfrom:literal, $gsize:literal, $gtail:literal);)?
        $(result $result:ident;)? $(availability $availability:ident;)?
        $(traits $($traits:ident $(($targ:expr))?),+;)? $(volatile $volatility:literal;)?
        $(host_route ($provider:expr, $fetch_kind:expr);)?
        $(import_route ($iprovider:expr, $import_kind:expr);)?
        $(three_d ($take:expr, $value:expr, $reference:expr);)?
        $(context [$($facility:ident),*];)? ;
    )*) => {
        /// Worksheet declarations in this family's member order.
        pub const ENTRIES: &[WorksheetDeclaration] = &[$({
            #[allow(unused_mut)]
            let mut item = WorksheetDeclaration {
                localized_names: None,
                context_facilities: None,
                id: FunctionId::new($code, $member), kind: crate::EntryKind::Worksheet, spelling: $spelling, notation: Notation::Call,
                availability: Availability::Unspecified, arity: calc_value::CallableArityShape::range($min, $max),
                groups: None, parameters: &[$(Parameter::of($pname, data_family!(@class $class))$(.entry(EntryClass::$entry))?$(.legacy(LegacyPlace::$legacy))?$(.$lifts())?),*],
                result: ResultForm::Value, demand: ArgumentDemand::Eager, traits: EntryTraits::NONE,
            };
            $(item.groups = Some(ArgumentGroups::new($gfrom, $gsize, $gtail));)?
            $(item.result = ResultForm::$result;)? $(item.availability = Availability::$availability;)?
            $(item.traits = EntryTraits::NONE$(.$traits($($targ)?))+;)?
            $(item.traits.volatile = $volatility;)?
            $(item.kind = crate::EntryKind::HostRoute { provider: $provider, route: crate::HostRouteKind::Fetch($fetch_kind) };)?
            $(item.kind = crate::EntryKind::HostRoute { provider: $iprovider, route: crate::HostRouteKind::Import($import_kind) };)?
            $(item.traits.three_d = ThreeD::new($take, $value, $reference);)?
            $(item.context_facilities = Some(&[$(ContextFacility::$facility),*]);)?
            item
        }),*];
    };
    (@class V) => { ParameterClass::Value };
    (@class R) => { ParameterClass::ValueOrReference };
    (@class F) => { ParameterClass::Reference };
}

/// Look up a declaration within one family fragment by stable ID.
///
/// # Panics
///
/// Panics if the fragment has no entry with this ID.
pub const fn find(
    entries: &'static [WorksheetDeclaration],
    id: FunctionId,
) -> WorksheetDeclaration {
    let mut i = 0;
    while i < entries.len() {
        if entries[i].id.raw() == id.raw() {
            return entries[i];
        }
        i += 1;
    }
    panic!("kernel has no declaration")
}

/// Probability distributions, densities and quantiles.
pub mod distributions {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 104;
    data_family! {
        code: CODE;
    1 "NORM.DIST" (4, 4) [V "x", V "mean", V "standard_dev", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    2 "NORMDIST" (4, 4) [V "x", V "mean", V "standard_dev", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    3 "NORM.INV" (3, 3) [V "probability", V "mean", V "standard_dev"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    4 "NORMINV" (3, 3) [V "probability", V "mean", V "standard_dev"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    5 "NORM.S.DIST" (2, 2) [V "z", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    6 "NORMSDIST" (1, 1) [V "z"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    7 "NORM.S.INV" (1, 1) [V "probability"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    8 "NORMSINV" (1, 1) [V "probability"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    9 "LOGNORM.DIST" (4, 4) [V "x", V "mean", V "standard_dev", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    10 "LOGNORMDIST" (3, 3) [V "x", V "mean", V "standard_dev"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    11 "LOGNORM.INV" (3, 3) [V "probability", V "mean", V "standard_dev"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    12 "LOGINV" (3, 3) [V "probability", V "mean", V "standard_dev"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    13 "CONFIDENCE" (3, 3) [V "alpha", V "standard_dev", V "size"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    14 "CONFIDENCE.NORM" (3, 3) [V "alpha", V "standard_dev", V "size"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    15 "CONFIDENCE.T" (3, 3) [V "alpha", V "standard_dev", V "size"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    16 "GAUSS" (1, 1) [V "z"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    17 "PHI" (1, 1) [V "x"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    20 "CHISQ.DIST" (3, 3) [V "x", V "deg_freedom", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    21 "CHISQ.DIST.RT" (2, 2) [V "x", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    22 "CHIDIST" (2, 2) [V "x", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    23 "CHISQ.INV" (2, 2) [V "probability", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    24 "CHISQ.INV.RT" (2, 2) [V "probability", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    25 "CHIINV" (2, 2) [V "probability", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    30 "F.DIST" (4, 4) [V "x", V "deg_freedom1", V "deg_freedom2", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    31 "F.DIST.RT" (3, 3) [V "x", V "deg_freedom1", V "deg_freedom2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    32 "FDIST" (3, 3) [V "x", V "deg_freedom1", V "deg_freedom2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    33 "F.INV" (3, 3) [V "probability", V "deg_freedom1", V "deg_freedom2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    34 "F.INV.RT" (3, 3) [V "probability", V "deg_freedom1", V "deg_freedom2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    35 "FINV" (3, 3) [V "probability", V "deg_freedom1", V "deg_freedom2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    40 "T.DIST" (3, 3) [V "x", V "deg_freedom", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    41 "T.DIST.RT" (2, 2) [V "x", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    42 "T.DIST.2T" (2, 2) [V "x", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    43 "TDIST" (3, 3) [V "x", V "deg_freedom", V "tails"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    44 "T.INV" (2, 2) [V "probability", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    45 "T.INV.2T" (2, 2) [V "probability", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    46 "TINV" (2, 2) [V "probability", V "deg_freedom"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    50 "BETA.DIST" (4, 6) [V "x", V "alpha", V "beta", V "cumulative", V "A", V "B"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    51 "BETADIST" (3, 5) [V "x", V "alpha", V "beta", V "A", V "B"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    52 "BETA.INV" (3, 5) [V "probability", V "alpha", V "beta", V "A", V "B"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    53 "BETAINV" (3, 5) [V "probability", V "alpha", V "beta", V "A", V "B"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    54 "GAMMA.DIST" (4, 4) [V "x", V "alpha", V "beta", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    55 "GAMMADIST" (4, 4) [V "x", V "alpha", V "beta", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    56 "GAMMA.INV" (3, 3) [V "probability", V "alpha", V "beta"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    57 "GAMMAINV" (3, 3) [V "probability", V "alpha", V "beta"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    58 "GAMMA" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    59 "GAMMALN" (1, 1) [V "x"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    60 "GAMMALN.PRECISE" (1, 1) [V "x"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    61 "WEIBULL.DIST" (4, 4) [V "x", V "alpha", V "beta", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    62 "WEIBULL" (4, 4) [V "x", V "alpha", V "beta", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    63 "EXPON.DIST" (3, 3) [V "x", V "lambda", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    64 "EXPONDIST" (3, 3) [V "x", V "lambda", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    70 "BINOM.DIST" (4, 4) [V "number_s", V "trials", V "probability_s", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    71 "BINOMDIST" (4, 4) [V "number_s", V "trials", V "probability_s", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    72 "BINOM.DIST.RANGE" (3, 4) [V "trials", V "probability_s", V "number_s", V "number_s2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    73 "BINOM.INV" (3, 3) [V "trials", V "probability_s", V "alpha"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    74 "CRITBINOM" (3, 3) [V "trials", V "probability_s", V "alpha"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    75 "POISSON.DIST" (3, 3) [V "x", V "mean", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    76 "POISSON" (3, 3) [V "x", V "mean", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    77 "HYPGEOM.DIST" (5, 5) [V "sample_s", V "number_sample", V "population_s", V "number_pop", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    78 "HYPGEOMDIST" (4, 4) [V "sample_s", V "number_sample", V "population_s", V "number_pop"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    79 "NEGBINOM.DIST" (4, 4) [V "number_f", V "number_s", V "probability_s", V "cumulative"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    80 "NEGBINOMDIST" (3, 3) [V "number_f", V "number_s", V "probability_s"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    90 "ERF" (1, 2) [V "lower_limit", V "upper_limit"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    91 "ERF.PRECISE" (1, 1) [V "x"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    92 "ERFC" (1, 1) [V "x"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    93 "ERFC.PRECISE" (1, 1) [V "x"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    100 "CHISQ.TEST" (2, 2) [R "actual_range" ~ ArrayAtRoot, R "expected_range" ~ ArrayAtRoot] traits num_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    101 "CHITEST" (2, 2) [R "actual_range" ~ ArrayAtRoot, R "expected_range" ~ ArrayAtRoot] traits num_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    102 "F.TEST" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits num_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    103 "FTEST" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits num_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    104 "T.TEST" (4, 4) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot, V "tails", V "type"] traits take_reference_array; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    105 "TTEST" (4, 4) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot, V "tails", V "type"] traits take_reference_array; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    106 "Z.TEST" (2, 3) [R "array" ~ AggregateAtRoot, V "x", V "sigma"] traits first_cell_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    107 "ZTEST" (2, 3) [R "array" ~ AggregateAtRoot, V "x", V "sigma"] traits first_cell_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    }
}

/// Coupon schedules, security prices and yields.
pub mod bonds {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 301;
    data_family! {
        code: CODE;
    1 "PRICE" (6, 7) [V "settlement", V "maturity", V "rate", V "yld", V "redemption", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    2 "YIELD" (6, 7) [V "settlement", V "maturity", V "rate", V "pr", V "redemption", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    3 "DURATION" (5, 6) [V "settlement", V "maturity", V "coupon", V "yld", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    4 "MDURATION" (5, 6) [V "settlement", V "maturity", V "coupon", V "yld", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    5 "PRICEMAT" (5, 6) [V "settlement", V "maturity", V "issue", V "rate", V "yld", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    6 "YIELDMAT" (5, 6) [V "settlement", V "maturity", V "issue", V "rate", V "pr", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    7 "YIELDDISC" (4, 5) [V "settlement", V "maturity", V "pr", V "redemption", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    8 "ACCRINT" (6, 8) [V "issue", V "first_interest", V "settlement", V "rate", V "par", V "frequency", V "basis", V "calc_method"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    9 "ACCRINTM" (4, 5) [V "issue", V "settlement", V "rate", V "par", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    10 "COUPDAYBS" (3, 4) [V "settlement", V "maturity", V "frequency", V "basis"] three_d (None, Some(&[0, 1]), Some(&[2, 3])); context [NumericMode, Environment, NumberSeparators]; ;
    11 "COUPDAYS" (3, 4) [V "settlement", V "maturity", V "frequency", V "basis"] three_d (None, Some(&[0, 1]), Some(&[2, 3])); context [NumericMode, Environment, NumberSeparators]; ;
    12 "COUPDAYSNC" (3, 4) [V "settlement", V "maturity", V "frequency", V "basis"] three_d (None, Some(&[0, 1]), Some(&[2, 3])); context [NumericMode, Environment, NumberSeparators]; ;
    13 "COUPNCD" (3, 4) [V "settlement", V "maturity", V "frequency", V "basis"] three_d (None, Some(&[0, 1]), Some(&[2, 3])); context [NumericMode, Environment, NumberSeparators]; ;
    14 "COUPNUM" (3, 4) [V "settlement", V "maturity", V "frequency", V "basis"] three_d (None, Some(&[0, 1]), Some(&[2, 3])); context [NumericMode, Environment, NumberSeparators]; ;
    15 "COUPPCD" (3, 4) [V "settlement", V "maturity", V "frequency", V "basis"] three_d (None, Some(&[0, 1]), Some(&[2, 3])); context [NumericMode, Environment, NumberSeparators]; ;
    16 "DISC" (4, 5) [V "settlement", V "maturity", V "pr", V "redemption", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    17 "INTRATE" (4, 5) [V "settlement", V "maturity", V "investment", V "redemption", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    18 "RECEIVED" (4, 5) [V "settlement", V "maturity", V "investment", V "discount", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    19 "PRICEDISC" (4, 5) [V "settlement", V "maturity", V "discount", V "redemption", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    20 "TBILLEQ" (3, 3) [V "settlement", V "maturity", V "discount"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    21 "TBILLPRICE" (3, 3) [V "settlement", V "maturity", V "discount"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    22 "TBILLYIELD" (3, 3) [V "settlement", V "maturity", V "pr"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    23 "ODDFPRICE" (8, 9) [V "settlement", V "maturity", V "issue", V "first_coupon", V "rate", V "yld", V "redemption", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    24 "ODDFYIELD" (8, 9) [V "settlement", V "maturity", V "issue", V "first_coupon", V "rate", V "pr", V "redemption", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    25 "ODDLPRICE" (7, 8) [V "settlement", V "maturity", V "last_interest", V "rate", V "yld", V "redemption", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    26 "ODDLYIELD" (7, 8) [V "settlement", V "maturity", V "last_interest", V "rate", V "pr", V "redemption", V "frequency", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    }
}

/// Mathematical, trigonometric and matrix functions.
pub mod math {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 100;
    data_family! {
        code: CODE;
    1 "ACOS" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    2 "ACOSH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    3 "ACOT" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    4 "ACOTH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    5 "ASIN" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    6 "ASINH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    7 "ATAN" (1, 1) [V "number"] traits retain_subnormal_output; three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    8 "ATAN2" (2, 2) [V "x_num", V "y_num"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    9 "ATANH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    10 "COS" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    11 "COSH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    12 "COT" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    13 "COTH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    14 "CSC" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    15 "CSCH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    16 "SEC" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    17 "SECH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    18 "SIN" (1, 1) [V "number"] traits retain_subnormal_output; three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    19 "SINH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    20 "TAN" (1, 1) [V "number"] traits retain_subnormal_output; three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    21 "TANH" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    22 "DEGREES" (1, 1) [V "angle"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    23 "RADIANS" (1, 1) [V "angle"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    24 "PI" (0, 0) [] context [NumericMode]; ;
    25 "EXP" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    26 "LN" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    27 "LOG" (1, 2) [V "number", V "base"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    28 "LOG10" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    29 "SQRT" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    30 "SQRTPI" (1, 1) [V "number"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    31 "POWER" (2, 2) [V "number", V "power"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    32 "FACT" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    33 "FACTDOUBLE" (1, 1) [V "number"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    34 "COMBIN" (2, 2) [V "number", V "number_chosen"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    35 "COMBINA" (2, 2) [V "number", V "number_chosen"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    36 "PERMUT" (2, 2) [V "number", V "number_chosen"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    37 "PERMUTATIONA" (2, 2) [V "number", V "number_chosen"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    38 "GCD" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references, reads_in_turn; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    39 "LCM" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references, reads_in_turn; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    40 "MULTINOMIAL" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    41 "ARABIC" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators]; ;
    42 "ROMAN" (1, 2) [V "number", V "form"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    43 "BASE" (2, 3) [V "number", V "radix", V "min_length"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    44 "DECIMAL" (2, 2) [V "text", V "radix"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    45 "SERIESSUM" (4, 4) [V "x", V "n", V "m", R "coefficients" ~ AggregateAtRoot] traits value_error_references, reads_in_turn; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    46 "SUMX2MY2" (2, 2) [R "array_x" ~ ArrayAtRoot, R "array_y" ~ ArrayAtRoot] traits num_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    47 "SUMX2PY2" (2, 2) [R "array_x" ~ ArrayAtRoot, R "array_y" ~ ArrayAtRoot] traits num_error_references, reads_in_turn; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    48 "SUMXMY2" (2, 2) [R "array_x" ~ ArrayAtRoot, R "array_y" ~ ArrayAtRoot] traits num_error_references, reads_in_turn; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    49 "MDETERM" (1, 1) [R "array" ~ ArrayAtRoot] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    50 "MINVERSE" (1, 1) [R "array" ~ ArrayAlways] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    51 "MMULT" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits value_error_references, reads_in_turn; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    52 "MUNIT" (1, 1) [V "dimension" ~ SingleValue] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    }
}

/// Functions that invoke a LAMBDA for an array or accumulator.
pub mod lambda_helpers {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 311;
    data_family! {
        code: CODE;
    1 "MAP" (2, 254) [R "array1" ~ ArrayAtRoot, R "lambda_or_array2" ~ AggregateAtRootTwice] traits take_reference_array; three_d (None, Some(&[0]), Some(&[1, usize::MAX])); context [NumericMode, Cells, Callables]; ;
    2 "REDUCE" (3, 3) [R "initial_value" ~ AggregateAtRoot, R "array" ~ ArrayAtRoot, V "lambda"] result MayBeEither; traits take_reference_array; three_d (None, Some(&[1]), Some(&[0, 2])); context [NumericMode, Cells, Callables]; ;
    3 "SCAN" (3, 3) [R "initial_value" ~ AggregateAtRoot, R "array" ~ ArrayAtRoot, V "lambda"] traits take_reference_array; three_d (None, Some(&[1]), Some(&[0, 2])); context [NumericMode, Cells, Callables]; ;
    4 "BYROW" (1, 2) [R "array" ~ ArrayAtRoot, V "lambda"] traits take_reference_array; three_d (None, Some(&[0]), Some(&[1])); context [NumericMode, Cells, Callables]; ;
    5 "BYCOL" (1, 2) [R "array" ~ ArrayAtRoot, V "lambda"] traits take_reference_array; three_d (None, Some(&[0]), Some(&[1])); context [NumericMode, Cells, Callables]; ;
    6 "MAKEARRAY" (3, 3) [V "rows", V "cols", R "lambda" ~ AggregateAtRoot] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators, Callables]; ;
    }
}

/// Descriptive statistics, regression and statistical tests.
pub mod statistics {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 103;
    data_family! {
        code: CODE;
    1 "AVEDEV" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    2 "DEVSQ" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    3 "GEOMEAN" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    4 "HARMEAN" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    5 "MEDIAN" (1, 255) [R "number1" ~ AggregateUnderArray, R "number2" ~ AggregateUnderArrayRepeated] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    6 "MODE" (1, 255) [R "number1" ~ ArrayAtRoot, R "number2" ~ ArrayAtRootRepeated] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    7 "MODE.SNGL" (1, 255) [R "number1" ~ ArrayAtRoot, R "number2" ~ ArrayAtRootRepeated] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    8 "MODE.MULT" (1, 255) [R "number1" ~ ArrayAtRoot, R "number2" ~ ArrayAtRootRepeated] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    9 "LARGE" (2, 2) [R "array" ~ AggregateAtRoot, V "k"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    10 "SMALL" (2, 2) [R "array" ~ AggregateAtRoot, V "k"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    11 "RANK" (2, 3) [V "number" + number, F "ref" @Reference, V "order"] traits lift_dynamic_references; three_d (Some(&[1]), None, Some(&[0, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    12 "RANK.EQ" (2, 3) [V "number" + number, F "ref" @Reference, V "order"] traits lift_dynamic_references; three_d (Some(&[1]), None, Some(&[0, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    13 "RANK.AVG" (2, 3) [V "number" + number, F "ref" @Reference, V "order"] traits lift_dynamic_references; three_d (Some(&[1]), None, Some(&[0, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    14 "PERCENTILE" (2, 2) [R "array" ~ AggregateAtRoot, V "k"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    15 "PERCENTILE.INC" (2, 2) [R "array" ~ AggregateAtRoot, V "k"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    16 "PERCENTILE.EXC" (2, 2) [R "array" ~ AggregateAtRoot, V "k"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    17 "QUARTILE" (2, 2) [R "array" ~ AggregateAtRoot, V "quart"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    18 "QUARTILE.INC" (2, 2) [R "array" ~ AggregateAtRoot, V "quart"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    19 "QUARTILE.EXC" (2, 2) [R "array" ~ AggregateAtRoot, V "quart"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    20 "PERCENTRANK" (2, 3) [R "array" ~ AggregateAtRoot, V "x", V "significance"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    21 "PERCENTRANK.INC" (2, 3) [R "array" ~ AggregateAtRoot, V "x", V "significance"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    22 "PERCENTRANK.EXC" (2, 3) [R "array" ~ AggregateAtRoot, V "x", V "significance"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    23 "STDEV" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    24 "STDEV.S" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    25 "STDEV.P" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    26 "STDEVA" (1, 255) [R "value1" ~ AggregateAtRoot, R "value2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    27 "STDEVP" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    28 "STDEVPA" (1, 255) [R "value1" ~ AggregateAtRoot, R "value2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    29 "VAR" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    30 "VAR.S" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    31 "VAR.P" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    32 "VARA" (1, 255) [R "value1" ~ AggregateAtRoot, R "value2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    33 "VARP" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    34 "VARPA" (1, 255) [R "value1" ~ AggregateAtRoot, R "value2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    35 "COVAR" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    36 "COVARIANCE.P" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    37 "COVARIANCE.S" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    38 "CORREL" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    39 "PEARSON" (2, 2) [R "array1" ~ ArrayAtRoot, R "array2" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    40 "RSQ" (2, 2) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    41 "SLOPE" (2, 2) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    42 "INTERCEPT" (2, 2) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    43 "STEYX" (2, 2) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    44 "FORECAST" (3, 3) [V "x", R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot] traits take_reference_array, reads_in_pairs; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    45 "FORECAST.LINEAR" (3, 3) [V "x", R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot] traits take_reference_array; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    46 "KURT" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    47 "SKEW" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    48 "SKEW.P" (1, 255) [R "number1" ~ AggregateAtRoot, R "number2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    49 "TRIMMEAN" (2, 2) [R "array" ~ AggregateAtRoot, V "percent"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    50 "STANDARDIZE" (3, 3) [V "x", V "mean", V "standard_dev"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    51 "FISHER" (1, 1) [V "x"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    52 "FISHERINV" (1, 1) [V "y"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    53 "PROB" (3, 4) [R "x_range" ~ ArrayAtRoot, R "prob_range" ~ ArrayAtRoot, V "lower_limit", V "upper_limit"] traits num_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    // The data read each reference of an array of references as its first cell; the bins refuse such
    // an array whole, so they are given the references (Excel 16.0.20625, work-FREQUENCY-1).
    54 "FREQUENCY" (2, 2) [R "data_array" ~ ArrayAtRoot, R "bins_array" ~ ArrayAtRoot + kept_references] traits first_cell_references; three_d (Some(&[0, 1]), None, None); context [NumericMode, Cells]; ;
    // const and stats take a reference whole, read at its first cell, and lift over an array
    // constant (Excel 16.0.20625, lane cf-stats: LINEST(A1:A4,B1:B4,C1:C2) over FALSE, TRUE gives
    // one fit, the one without a constant; LINEST(A1:A4,B1:B4,{TRUE,FALSE}) spills two).
    55 "TREND" (1, 4) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot, R "new_xs", R "const" + lifts_arrays] traits value_error_references, lift_references_from(3); three_d (None, Some(&[]), None); context [NumericMode, Cells]; ;
    56 "GROWTH" (1, 4) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAtRoot, R "new_xs", R "const" + lifts_arrays] traits value_error_references, lift_references_from(3); three_d (None, Some(&[]), None); context [NumericMode, Cells]; ;
    57 "LINEST" (1, 4) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAlways, R "const" + lifts_arrays, R "stats" + lifts_arrays] traits value_error_references, lift_references_from(2); three_d (None, Some(&[]), None); context [NumericMode, Cells]; ;
    58 "LOGEST" (1, 4) [R "known_ys" ~ ArrayAtRoot, R "known_xs" ~ ArrayAlways, R "const" + lifts_arrays, R "stats" + lifts_arrays] traits value_error_references, lift_references_from(2); three_d (None, Some(&[]), None); context [NumericMode, Cells]; ;
    59 "FORECAST.ETS" (3, 6) [V "target_date", R "values" ~ ArrayAlways, R "timeline" ~ ArrayAlways, V "seasonality", V "data_completion", V "aggregation"] traits no_number_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    60 "FORECAST.ETS.CONFINT" (3, 7) [V "target_date", R "values" ~ ArrayAlways, R "timeline" ~ ArrayAlways, V "confidence_level", V "seasonality", V "data_completion", V "aggregation"] traits no_number_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    61 "FORECAST.ETS.SEASONALITY" (2, 4) [R "values" ~ ArrayAlways, R "timeline" ~ ArrayAlways, V "data_completion", V "aggregation"] traits no_number_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    62 "FORECAST.ETS.STAT" (3, 6) [R "values" ~ ArrayAlways, R "timeline" ~ ArrayAlways, V "statistic_type", V "seasonality", V "data_completion", V "aggregation"] traits no_number_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    }
}

/// Array grouping and pivoting functions.
pub mod grouping {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 321;
    /// Stable ID for `GROUPBY`.
    pub const GROUPBY: FunctionId = FunctionId::new(CODE, 1);
    /// Stable ID for `PIVOTBY`.
    pub const PIVOTBY: FunctionId = FunctionId::new(CODE, 2);
    data_family! {
        code: CODE;
    1 "GROUPBY" (3, 8) [R "row_fields" ~ ArrayAlways, R "values" ~ ArrayAlways + first_cell_references, R "function", V "field_headers", V "total_depth", R "sort_order", R "filter_array" ~ ArrayAlways, V "field_relationship"] traits value_error_references; three_d (None, Some(&[0, 1]), Some(&[3])); context [NumericMode, Cells, Environment, NumberSeparators, Callables]; ;
    2 "PIVOTBY" (4, 11) [R "row_fields" ~ ArrayAlways, R "col_fields" ~ ArrayAlways, R "values" ~ ArrayAlways + first_cell_references, R "function", V "field_headers", V "row_total_depth", R "row_sort_order", V "col_total_depth", R "col_sort_order", R "filter_array" ~ ArrayAlways, V "relative_to"] traits value_error_references; context [NumericMode, Cells, Environment, NumberSeparators, Callables]; ;
    }
}

/// Functions that read workbook, sheet, cell or application facts.
pub mod host_facts {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 204;
    /// Stable ID for `CELL`.
    pub const CELL: FunctionId = FunctionId::new(CODE, 1);
    /// Stable ID for `INFO`.
    pub const INFO: FunctionId = FunctionId::new(CODE, 2);
    /// Stable ID for `SHEET`.
    pub const SHEET: FunctionId = FunctionId::new(CODE, 3);
    /// Stable ID for `SHEETS`.
    pub const SHEETS: FunctionId = FunctionId::new(CODE, 4);
    /// Stable ID for `FORMULATEXT`.
    pub const FORMULATEXT: FunctionId = FunctionId::new(CODE, 5);
    /// Stable ID for `ADDRESS`.
    pub const ADDRESS: FunctionId = FunctionId::new(CODE, 6);
    /// Stable ID for `GETPIVOTDATA`.
    pub const GETPIVOTDATA: FunctionId = FunctionId::new(CODE, 7);
    /// Stable ID for `TRANSPOSE`.
    pub const TRANSPOSE: FunctionId = FunctionId::new(CODE, 8);
    data_family! {
        code: CODE;
    1 "CELL" (1, 2) [V "info_type", F "reference" @Reference] traits lift_dynamic_references; volatile true; three_d (None, Some(&[1]), Some(&[0])); context [NumericMode, Cells, Environment, NumberSeparators, Host]; ;
    2 "INFO" (1, 1) [V "type_text"] volatile true; three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, Host]; ;
    3 "SHEET" (0, 1) [R "value" ~ AggregateAtRoot] traits value_error_references; volatile true; three_d (Some(&[0]), None, None); context [NumericMode, Host]; ;
    4 "SHEETS" (0, 1) [R "reference" ~ ArrayAtRoot] traits value_error_references; volatile true; three_d (Some(&[0]), None, None); context [NumericMode, Host]; ;
    5 "FORMULATEXT" (1, 1) [F "reference" @Reference] traits lift_dynamic_references, lift_computed_array, shaped_by_reference; volatile true; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators, Host]; ;
    6 "ADDRESS" (2, 5) [V "row_num", V "column_num", V "abs_num", V "a1", V "sheet_text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    // Excel 20625 (dc-mlhgn) keeps a range whole in either leading slot
    // and calls once per element of an array of values or references.
    // Keep references intact there. Field names still take values.
    7 "GETPIVOTDATA" (2, 254) [R "data_field", R "pivot_table", V "field1", V "item1"] groups (2, 2, 0);
        traits lift_computed_array, take_reference_array; context [NumericMode, Cells, NumberSeparators, Host]; ;
    8 "TRANSPOSE" (1, 1) [R "array" ~ AggregateAlwaysIntersectReference + kept_references] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells]; ;
    9 "FIELDVALUE" (2, 2) [V "value" ~ SingleValue, V "field_name" ~ SingleValue] context [NumericMode, ExcelVersion]; ;
    }
}

/// Cash-flow, depreciation and interest functions.
pub mod financial {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 300;
    data_family! {
        code: CODE;
    1 "PV" (3, 5) [V "rate", V "nper", V "pmt", V "fv", V "type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    2 "FV" (3, 5) [V "rate", V "nper", V "pmt", V "pv", V "type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    3 "PMT" (3, 5) [V "rate", V "nper", V "pv", V "fv", V "type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    4 "NPER" (3, 5) [V "rate", V "pmt", V "pv", V "fv", V "type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    5 "RATE" (3, 6) [V "nper", V "pmt", V "pv", V "fv", V "type", V "guess"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    6 "NPV" (2, 255) [V "rate" ~ AggregateAtRoot, R "value1" ~ AggregateAtRoot, R "value2" ~ AggregateAtRootRepeated] traits first_cell_references; three_d (Some(&[1, usize::MAX]), None, Some(&[0])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    7 "IPMT" (4, 6) [V "rate", V "per", V "nper", V "pv", V "fv", V "type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    8 "PPMT" (4, 6) [V "rate", V "per", V "nper", V "pv", V "fv", V "type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    9 "ISPMT" (4, 4) [V "rate", V "per", V "nper", V "pv"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    10 "MIRR" (3, 3) [R "values" ~ ArrayAtRoot, V "finance_rate", V "reinvest_rate"] traits first_cell_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    11 "FVSCHEDULE" (2, 2) [V "principal", R "schedule" ~ AggregateAtRoot] traits value_error_references, reads_in_turn; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    12 "PDURATION" (3, 3) [V "rate", V "pv", V "fv"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    13 "RRI" (3, 3) [V "nper", V "pv", V "fv"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    14 "NOMINAL" (2, 2) [V "effect_rate", V "npery"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    15 "EFFECT" (2, 2) [V "nominal_rate", V "npery"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    16 "CUMIPMT" (6, 6) [V "rate", V "nper", V "pv", V "start_period", V "end_period", V "type"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    17 "CUMPRINC" (6, 6) [V "rate", V "nper", V "pv", V "start_period", V "end_period", V "type"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    18 "IRR" (1, 2) [R "values" ~ ArrayAtRoot, V "guess"] traits value_error_references, reads_in_turn; three_d (None, Some(&[0]), Some(&[1])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    19 "XNPV" (3, 3) [V "rate", R "values" ~ AggregateAtRoot, R "dates" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    20 "XIRR" (2, 3) [R "values" ~ AggregateAtRoot, R "dates" ~ AggregateAtRoot, V "guess"] traits one_cell_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    21 "SLN" (3, 3) [V "cost", V "salvage", V "life"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    22 "SYD" (4, 4) [V "cost", V "salvage", V "life", V "per"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    23 "DB" (4, 5) [V "cost", V "salvage", V "life", V "period", V "month"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    24 "DDB" (4, 5) [V "cost", V "salvage", V "life", V "period", V "factor"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    25 "VDB" (5, 7) [V "cost", V "salvage", V "life", V "start_period", V "end_period", V "factor", V "no_switch"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    26 "AMORLINC" (6, 7) [V "cost", V "date_purchased", V "first_period", V "salvage", V "period", V "rate", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    27 "AMORDEGRC" (6, 7) [V "cost", V "date_purchased", V "first_period", V "salvage", V "period", V "rate", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    28 "DOLLARDE" (2, 2) [V "fractional_dollar", V "fraction"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    29 "DOLLARFR" (2, 2) [V "decimal_dollar", V "fraction"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    }
}

/// Date serial, calendar and time functions.
pub mod dates {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 203;
    /// Stable ID for `WEEKNUM`.
    pub const WEEKNUM: FunctionId = FunctionId::new(CODE, 17);
    /// Stable ID for `ISOWEEKNUM`.
    pub const ISOWEEKNUM: FunctionId = FunctionId::new(CODE, 18);
    /// Stable ID for `YEAR`.
    pub const YEAR: FunctionId = FunctionId::new(CODE, 3);
    /// Stable ID for `MONTH`.
    pub const MONTH: FunctionId = FunctionId::new(CODE, 4);
    /// Stable ID for `DAY`.
    pub const DAY: FunctionId = FunctionId::new(CODE, 5);
    /// Stable ID for `HOUR`.
    pub const HOUR: FunctionId = FunctionId::new(CODE, 6);
    /// Stable ID for `MINUTE`.
    pub const MINUTE: FunctionId = FunctionId::new(CODE, 7);
    /// Stable ID for `SECOND`.
    pub const SECOND: FunctionId = FunctionId::new(CODE, 8);
    data_family! {
        code: CODE;
    1 "DATE" (3, 3) [V "year", V "month", V "day"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation, ExcelVersion]; ;
    2 "TIME" (3, 3) [V "hour", V "minute", V "second"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    3 "YEAR" (1, 1) [V "serial_number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    4 "MONTH" (1, 1) [V "serial_number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    5 "DAY" (1, 1) [V "serial_number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    6 "HOUR" (1, 1) [V "serial_number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    7 "MINUTE" (1, 1) [V "serial_number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    8 "SECOND" (1, 1) [V "serial_number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    9 "DAYS" (2, 2) [V "end_date", V "start_date"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    10 "DAYS360" (2, 3) [V "start_date", V "end_date", V "method"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    11 "DATEDIF" (3, 3) [V "start_date", V "end_date", V "unit"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    12 "DATEVALUE" (1, 1) [V "date_text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    13 "TIMEVALUE" (1, 1) [V "time_text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    14 "EDATE" (2, 2) [V "start_date", V "months"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators, WeekReset]; ;
    15 "EOMONTH" (2, 2) [V "start_date", V "months"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators, WeekReset]; ;
    16 "WEEKDAY" (1, 2) [V "serial_number", V "return_type"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    17 "WEEKNUM" (1, 2) [V "serial_number", V "return_type"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators, WeekState]; ;
    18 "ISOWEEKNUM" (1, 1) [V "date"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, WeekState]; ;
    19 "WORKDAY" (2, 3) [V "start_date", V "days", R "holidays" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    20 "WORKDAY.INTL" (2, 4) [V "start_date", V "days", V "weekend", R "holidays" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[0, 1, 3]), Some(&[2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    21 "NETWORKDAYS" (2, 3) [V "start_date", V "end_date", R "holidays" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    22 "NETWORKDAYS.INTL" (2, 4) [V "start_date", V "end_date", V "weekend", R "holidays" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[0, 1, 3]), Some(&[2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    23 "YEARFRAC" (2, 3) [V "start_date", V "end_date", V "basis"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    24 "NOW" (0, 0) [] volatile true; context [NumericMode, Environment]; ;
    25 "TODAY" (0, 0) [] volatile true; context [NumericMode, Environment]; ;
    }
}

/// Additional rounding and decimal-conversion functions.
pub mod rounding_more {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 101;
    data_family! {
        code: CODE;
    1 "CEILING.MATH" (1, 3) [V "number", V "significance", V "mode"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    2 "CEILING.PRECISE" (1, 2) [V "number", V "significance"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    3 "FLOOR.MATH" (1, 3) [V "number", V "significance", V "mode"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    4 "FLOOR.PRECISE" (1, 2) [V "number", V "significance"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    5 "ISO.CEILING" (1, 2) [V "number", V "significance"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    }
}

/// Engineering functions for bases, bits, complex numbers and special functions.
pub mod engineering {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 105;
    data_family! {
        code: CODE;
    1 "BIN2DEC" (1, 1) [V "number"] three_d (None, Some(&[]), None); context [NumericMode, NumberSeparators]; ;
    2 "BIN2HEX" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    3 "BIN2OCT" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    4 "DEC2BIN" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    5 "DEC2HEX" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    6 "DEC2OCT" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    7 "HEX2BIN" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    8 "HEX2DEC" (1, 1) [V "number"] three_d (None, Some(&[]), None); context [NumericMode, NumberSeparators]; ;
    9 "HEX2OCT" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    10 "OCT2BIN" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    11 "OCT2DEC" (1, 1) [V "number"] three_d (None, Some(&[]), None); context [NumericMode, NumberSeparators]; ;
    12 "OCT2HEX" (1, 2) [V "number", V "places"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    20 "BITAND" (2, 2) [V "number1", V "number2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    21 "BITOR" (2, 2) [V "number1", V "number2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    22 "BITXOR" (2, 2) [V "number1", V "number2"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    23 "BITLSHIFT" (2, 2) [V "number", V "shift_amount"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    24 "BITRSHIFT" (2, 2) [V "number", V "shift_amount"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    30 "COMPLEX" (2, 3) [V "real_num", V "i_num", V "suffix"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    31 "IMABS" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    32 "IMAGINARY" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    33 "IMARGUMENT" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    34 "IMREAL" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    35 "IMCONJUGATE" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    36 "IMCOS" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    37 "IMCOSH" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    38 "IMCOT" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    39 "IMCSC" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    40 "IMCSCH" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    41 "IMEXP" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    42 "IMLN" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    43 "IMLOG10" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    44 "IMLOG2" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    45 "IMSEC" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    46 "IMSECH" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    47 "IMSIN" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    48 "IMSINH" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    49 "IMSQRT" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    50 "IMTAN" (1, 1) [V "inumber"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    51 "IMDIV" (2, 2) [V "inumber1", V "inumber2"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    52 "IMPOWER" (2, 2) [V "inumber", V "number"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    53 "IMSUB" (2, 2) [V "inumber1", V "inumber2"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    54 "IMSUM" (1, 255) [R "inumber1" ~ AggregateAtRoot, R "inumber2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    55 "IMPRODUCT" (1, 255) [R "inumber1" ~ AggregateAtRoot, R "inumber2" ~ AggregateAtRootRepeated] traits value_error_references; three_d (None, Some(&[]), None); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    60 "BESSELI" (2, 2) [V "x", V "n"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    61 "BESSELJ" (2, 2) [V "x", V "n"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    62 "BESSELK" (2, 2) [V "x", V "n"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    63 "BESSELY" (2, 2) [V "x", V "n"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    70 "DELTA" (1, 2) [V "number1", V "number2"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    71 "GESTEP" (1, 2) [V "number", V "step"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    72 "CONVERT" (3, 3) [V "number", V "from_unit", V "to_unit"] three_d (None, Some(&[]), None); context [NumericMode, Environment, NumberSeparators]; ;
    }
}

/// Aggregates over database tables and criteria ranges.
pub mod database {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 205;
    data_family! {
        code: CODE;
    // The field takes a reference whole: an error held in its cell names the column whose label
    // is that error, where an error given directly is the result (Excel 16.0.20625, sweep280
    // dbf: DSUM(A1:D4,B1,F1:F2) with =1/0 in B1 sums column B, DSUM(A1:D4,1/0,F1:F2) is #DIV/0!).
    1 "DAVERAGE" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    2 "DCOUNT" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    3 "DCOUNTA" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    4 "DGET" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    5 "DMAX" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    6 "DMIN" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    7 "DPRODUCT" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    8 "DSTDEV" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    9 "DSTDEVP" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    10 "DSUM" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    11 "DVAR" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    12 "DVARP" (3, 3) [R "database" @Reference, R "field" + lifts_arrays, R "criteria" + lifts_arrays] traits lift_dynamic_references, computed_criteria; three_d (None, Some(&[]), None); context [NumericMode, Environment, Cells, NumberSeparators, Host, Callables]; ;
    }
}

/// Functions that create, select, sort or reshape arrays.
pub mod arrays {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 310;
    /// Stable ID for `SEQUENCE`.
    pub const SEQUENCE: FunctionId = FunctionId::new(CODE, 1);
    /// Stable ID for `FILTER`.
    pub const FILTER: FunctionId = FunctionId::new(CODE, 2);
    /// Stable ID for `SORT`.
    pub const SORT: FunctionId = FunctionId::new(CODE, 3);
    /// Stable ID for `SORTBY`.
    pub const SORTBY: FunctionId = FunctionId::new(CODE, 4);
    /// Stable ID for `UNIQUE`.
    pub const UNIQUE: FunctionId = FunctionId::new(CODE, 5);
    data_family! {
        code: CODE;
    1 "SEQUENCE" (1, 4) [V "rows" ~ SingleValue, V "columns" ~ SingleValue, V "start" ~ SingleValue, V "step" ~ SingleValue] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    2 "FILTER" (2, 3) [R "array" ~ ArrayAtRoot + kept_references, R "include" ~ ArrayAtRoot, R "if_empty" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[0, 1]), Some(&[2])); context [NumericMode, Cells]; ;
    3 "SORT" (1, 4) [R "array" ~ ArrayAtRoot + kept_references, R "sort_index" ~ ArrayAtRoot, R "sort_order", V "by_col"] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    4 "SORTBY" (2, 255) [R "array" ~ ArrayAtRoot + kept_references, R "by_array1" ~ ArrayAtRoot + kept_references, V "sort_order1" ~ AggregateAtRoot] groups (1, 2, 0); traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    5 "UNIQUE" (1, 3) [R "array" ~ ArrayAtRoot + kept_references, V "by_col", V "exactly_once"] three_d (None, None, Some(&[])); context [NumericMode, Cells, Host]; ;
    6 "TAKE" (2, 3) [R "array" ~ ArrayAtRoot + kept_references, V "rows", V "columns"] result MayBeReference; traits value_error_references; three_d (None, Some(&[0]), Some(&[1, 2])); context [NumericMode, Environment, NumberSeparators]; ;
    7 "DROP" (2, 3) [R "array" ~ ArrayAtRoot + kept_references, V "rows", V "columns"] result MayBeReference; traits value_error_references; three_d (None, Some(&[0]), Some(&[1, 2])); context [NumericMode, Environment, NumberSeparators]; ;
    8 "CHOOSEROWS" (2, 255) [R "array" ~ ArrayAtRoot + kept_references, R "row_num1" ~ AggregateAtRoot, R "row_num2" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[0]), Some(&[1, usize::MAX])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    9 "CHOOSECOLS" (2, 255) [R "array" ~ ArrayAtRoot + kept_references, R "col_num1" ~ AggregateAtRoot, R "col_num2" ~ AggregateAtRoot] traits value_error_references; three_d (None, Some(&[0]), Some(&[1, usize::MAX])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    10 "VSTACK" (1, 254) [R "array1" ~ ArrayAtRoot + kept_references, R "array2" ~ ArrayAtRootRepeated + kept_references] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells]; ;
    11 "HSTACK" (1, 254) [R "array1" ~ ArrayAtRoot + kept_references, R "array2" ~ ArrayAtRootRepeated + kept_references] traits value_error_references; three_d (Some(&[]), None, None); context [NumericMode, Cells]; ;
    12 "TOCOL" (1, 3) [R "array" ~ ArrayAtRoot + kept_references, V "ignore", V "scan_by_column"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    13 "TOROW" (1, 3) [R "array" ~ ArrayAtRoot + kept_references, V "ignore", V "scan_by_column"] traits value_error_references; three_d (Some(&[0]), None, Some(&[1, 2])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    14 "WRAPROWS" (2, 3) [R "vector" ~ ArrayAtRoot + kept_references, V "wrap_count", V "pad_with"] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    15 "WRAPCOLS" (2, 3) [R "vector" ~ ArrayAtRoot + kept_references, V "wrap_count", V "pad_with"] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    16 "EXPAND" (2, 4) [R "array" ~ ArrayAtRoot + kept_references, V "rows", V "columns", R "pad_with" ~ AggregateAtRoot] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    }
}

/// Subtotal and aggregate functions with nested-subtotal behavior.
pub mod subtotal {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 102;
    /// Stable ID for `SUBTOTAL`.
    pub const SUBTOTAL: FunctionId = FunctionId::new(CODE, 1);
    /// Stable ID for `AGGREGATE`.
    pub const AGGREGATE: FunctionId = FunctionId::new(CODE, 2);
    data_family! {
        code: CODE;
    1 "SUBTOTAL" (2, 255) [V "function_num" + number, F "ref1" @Reference ~ ArrayAlwaysLiftReferences, F "ref2" @Reference ~ ArrayAlwaysLiftReferencesRepeated] traits skip_nested_subtotals, lift_dynamic_references; three_d (None, Some(&[1, usize::MAX]), Some(&[0])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    2 "AGGREGATE" (3, 253) [V "function_num" + number, V "options" + number, R "ref1" ~ ArrayAtRoot + kept_references, R "ref2" ~ AggregateAtRoot, R "ref3" @Reference] traits skip_nested_subtotals, value_error_references, lift_references_after_ref1; three_d (None, Some(&[2, usize::MAX]), Some(&[0, 1])); context [NumericMode, Cells, Environment, NumberSeparators, Host]; ;
    }
}

/// Formatting, parsing and hyperlink functions.
pub mod text_format {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 202;
    /// Stable ID for `HYPERLINK`.
    pub const HYPERLINK: FunctionId = FunctionId::new(CODE, 21);
    data_family! {
        code: CODE;
    1 "VALUE" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    2 "TEXT" (2, 2) [V "value", V "format_text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    3 "FIXED" (1, 3) [V "number", V "decimals", V "no_commas"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    4 "DOLLAR" (1, 2) [V "number", V "decimals"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    5 "NUMBERVALUE" (1, 3) [V "text", V "decimal_separator", V "group_separator"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    6 "VALUETOTEXT" (1, 2) [V "value", V "format"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    7 "ARRAYTOTEXT" (1, 2) [R "array" ~ ArrayAtRoot, V "format"] traits take_reference_array; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    8 "BAHTTEXT" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    9 "ASC" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    10 "DBCS" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    100 "JIS" (1, 1) [V "text"] availability AbsentOnWindows; context []; ;
    12 "PHONETIC" (1, 1) [F "reference" @Reference] traits lift_dynamic_references; three_d (None, Some(&[]), None); context [NumericMode, Environment]; ;
    13 "TEXTBEFORE" (2, 6) [V "text", R "delimiter" ~ AggregateIntersectReference, V "instance_num", V "match_mode", V "match_end", V "if_not_found"] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    14 "TEXTAFTER" (2, 6) [V "text", R "delimiter" ~ AggregateIntersectReference, V "instance_num", V "match_mode", V "match_end", V "if_not_found"] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    15 "TEXTSPLIT" (2, 6) [V "text" ~ SingleValue, R "col_delimiter" ~ AggregateIntersectReference, R "row_delimiter" ~ AggregateIntersectReference, V "ignore_empty" ~ SingleValue, V "match_mode" ~ SingleValue, R "pad_with" ~ AggregateIntersectReference] traits value_error_references; three_d (None, None, Some(&[])); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    16 "REGEXTEST" (2, 3) [V "text", V "pattern", V "case_sensitivity"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    17 "REGEXEXTRACT" (2, 4) [V "text" ~ SingleValue, V "pattern" ~ SingleValue, V "return_mode" ~ SingleValue, V "case_sensitivity" ~ SingleValue] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    18 "REGEXREPLACE" (3, 5) [V "text", V "pattern", V "replacement", V "occurrence", V "case_sensitivity"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    19 "ENCODEURL" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators]; ;
    20 "FILTERXML" (2, 2) [V "xml", V "xpath"] traits intersect_legacy_result; three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    21 "HYPERLINK" (1, 2) [V "link_location", V "friendly_name"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators]; ;
    22 "USDOLLAR" (1, 2) [V "number", V "decimals"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    }
}

/// Text search, transformation and character functions.
pub mod text_functions {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 200;
    /// Stable ID for `CONCATENATE`.
    pub const CONCATENATE: FunctionId = FunctionId::new(CODE, 28);
    data_family! {
        code: CODE;
    1 "CHAR" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    2 "CODE" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    3 "UNICHAR" (1, 1) [V "number"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    4 "UNICODE" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators]; ;
    5 "LEN" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    6 "LEFT" (1, 2) [V "text", V "num_chars"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    7 "RIGHT" (1, 2) [V "text", V "num_chars"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    8 "MID" (3, 3) [V "text", V "start_num", V "num_chars"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    9 "LENB" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    10 "LEFTB" (1, 2) [V "text", V "num_bytes"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    11 "RIGHTB" (1, 2) [V "text", V "num_bytes"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    12 "MIDB" (3, 3) [V "text", V "start_num", V "num_bytes"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    13 "UPPER" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    14 "LOWER" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    15 "PROPER" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    16 "TRIM" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    17 "CLEAN" (1, 1) [V "text"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    18 "REPT" (2, 2) [V "text", V "number_times"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    19 "EXACT" (2, 2) [V "text1", V "text2"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    20 "FIND" (2, 3) [V "find_text", V "within_text", V "start_num"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    21 "FINDB" (2, 3) [V "find_text", V "within_text", V "start_num"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    22 "SEARCH" (2, 3) [V "find_text", V "within_text", V "start_num"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    23 "SEARCHB" (2, 3) [V "find_text", V "within_text", V "start_num"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    24 "REPLACE" (4, 4) [V "old_text", V "start_num", V "num_chars", V "new_text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    25 "REPLACEB" (4, 4) [V "old_text", V "start_num", V "num_bytes", V "new_text"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators]; ;
    26 "SUBSTITUTE" (3, 4) [V "text", V "old_text", V "new_text", V "instance_num"] three_d (None, None, Some(&[])); context [NumericMode, Environment, NumberSeparators, LotusEvaluation]; ;
    27 "T" (1, 1) [R "value" ~ LiftReferences] traits lift_dynamic_references; three_d (None, Some(&[]), None); context [NumericMode, Cells]; ;
    28 "CONCATENATE" (1, 255) [V "text1", V "text2"] three_d (None, None, Some(&[])); context [NumericMode, NumberSeparators, LotusEvaluation]; ;
    29 "CONCAT" (1, 254) [R "text1" ~ AggregateAtRoot, R "text2" ~ AggregateAtRootRepeated] traits value_error_references, reads_in_turn; three_d (Some(&[]), None, None); context [NumericMode, Cells, NumberSeparators]; ;
    30 "TEXTJOIN" (3, 252) [R "delimiter" ~ AggregateAtRoot, V "ignore_empty" ~ AggregateAtRoot, R "text1" ~ AggregateAtRoot, R "text2" ~ AggregateAtRootRepeated] traits value_error_references, reads_in_turn; three_d (Some(&[0, 2, usize::MAX]), None, Some(&[1])); context [NumericMode, Cells, NumberSeparators]; ;
    }
}

/// Worksheet functions that draw random values.
pub mod random {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 106;
    data_family! {
        code: CODE;
    1 "RAND" (0, 0) [] volatile true; context [NumericMode, Random]; ;
    2 "RANDBETWEEN" (2, 2) [V "bottom", V "top"] volatile true; three_d (None, Some(&[]), None); context [NumericMode, Random, Environment, NumberSeparators]; ;
    3 "RANDARRAY" (0, 5) [V "rows" ~ SingleValue, V "columns" ~ SingleValue, V "min" ~ SingleValue, V "max" ~ SingleValue, V "whole_number" ~ SingleValue] volatile true; context [NumericMode, Random, Environment, NumberSeparators]; ;
    }
}

/// Functions for multidimensional cube data. Each runs once per cell of an array or a range at
/// every argument but the member or set expression of CUBEMEMBER, CUBEVALUE and CUBESET, which
/// reads several members as one tuple (Excel 16.0.20625, sweep280 cube1, 2026-12-17, 78 calls:
/// `=CUBESET("a","x","c",1,D2:D3)` spills two answers, `=CUBESET("a",D2:D3,"c",1,"s")` is one).
pub mod cube_functions {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 324;
    data_family! {
        code: CODE;
    1 "CUBEMEMBER" (2, 3) [R "connection" + kernel_lifts, R "member_expression", R "caption" + kernel_lifts] traits value_error_references; context [NumericMode, Cells, NumberSeparators, Host]; ;
    2 "CUBEVALUE" (1, 127) [R "connection" + kernel_lifts, R "member_expression"] traits value_error_references; context [NumericMode, Cells, NumberSeparators, Host]; ;
    3 "CUBESET" (2, 5) [R "connection" + kernel_lifts, R "set_expression", R "caption" + kernel_lifts, R "sort_order" + kernel_lifts, R "sort_by" + kernel_lifts] traits value_error_references; context [NumericMode, Cells, Environment, NumberSeparators, Host]; ;
    4 "CUBESETCOUNT" (1, 1) [R "set" + kernel_lifts] traits value_error_references; context [NumericMode, Cells]; ;
    5 "CUBERANKEDMEMBER" (3, 4) [R "connection" + kernel_lifts, R "set_expression" + kernel_lifts, R "rank" + kernel_lifts, R "caption" + kernel_lifts] traits value_error_references; context [NumericMode, Cells, Environment, NumberSeparators, Host]; ;
    6 "CUBEMEMBERPROPERTY" (3, 3) [R "connection" + kernel_lifts, R "member_expression" + kernel_lifts, R "property" + kernel_lifts] traits value_error_references; context [NumericMode, Cells, NumberSeparators, Host]; ;
    7 "CUBEKPIMEMBER" (3, 4) [R "connection" + kernel_lifts, R "kpi_name" + kernel_lifts, R "kpi_property" + kernel_lifts, R "caption" + kernel_lifts] traits value_error_references; context [NumericMode, Cells, Environment, NumberSeparators, Host]; ;
    }
}

/// Host-routed functions that fetch a resource.
pub mod fetching {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 323;
    data_family! {
        code: CODE;
    1 "WEBSERVICE" (1, 1) [V "url"] volatile true; host_route (crate::FETCH_PROVIDER, crate::FetchKind::Text); context [NumericMode]; ;
    2 "IMAGE" (1, 5) [V "source", V "alt_text", V "sizing", V "height", V "width"] host_route (crate::FETCH_PROVIDER, crate::FetchKind::Picture); context [NumericMode]; ;
    }
}

/// Host-routed functions that import text data.
pub mod importing {
    use super::*;
    /// Stable family code used by the entries in this fragment.
    pub const CODE: u16 = 326;
    data_family! {
        code: CODE;
    1 "IMPORTCSV" (1, 5) [V "path", V "skip_rows", V "take_rows", V "text_only", V "locale"] import_route (crate::IMPORT_PROVIDER, crate::ImportKind::Csv); context [NumericMode, Environment, NumberSeparators]; ;
    2 "IMPORTTEXT" (1, 7) [V "path", R "delimiter" ~ AggregateAtRoot, V "skip_rows", V "take_rows", V "encoding", V "text_only", V "locale"] import_route (crate::IMPORT_PROVIDER, crate::ImportKind::Text); context [NumericMode, Cells, Environment, NumberSeparators]; ;
    }
}
