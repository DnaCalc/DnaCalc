//! What the family fragments ported from OxFunc share: the declaration macro
//! [`ported_shared_family!`], the argument readers, which coerce through [`crate::coerce`] like every
//! other kernel, and the publication of a ported kernel's result.
//!
//! The shared data crate holds each ported family's parameter and call metadata. This module
//! attaches kernels by stable ID and supplies the argument readers. Generated kernels refuse an
//! array given to a value parameter and use a binary64 arithmetic site, as before the split.

use super::aggregate::{self, Held, Origin};
use super::ParameterClass;
use crate::call::EvalServices;
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::value::{ArrayShape, CalcArray, CalcValue, CoreRef, ExcelText, WorksheetErrorCode};
use calc_catalogue::DeclarationRef;

/// Attaches existing kernels to the shared declarations by stable ID.
macro_rules! attach_family {
    (code: $code:expr; declarations: $decl:path; $($id:ident => $kind:ident($kernel:ident);)*) => {
        const fn attach(data: calc_catalogue::WorksheetDeclaration) -> super::CatalogueEntry {
            let kernel = match data.id.raw() {
                $(x if x == $id.raw() => super::Kernel::$kind($kernel),)*
                _ => panic!("declaration has no attached kernel or refusal"),
            };
            super::CatalogueEntry {
                id: data.id, spelling: data.spelling, notation: data.notation, kind: data.kind,
                availability: data.availability, arity: data.arity, groups: data.groups,
                parameters: data.parameters, result: data.result, demand: data.demand, traits: data.traits, kernel,
            }
        }
        const ENTRIES: [super::CatalogueEntry; $decl.len()] = {
            assert!($decl.len() == <[()]>::len(&[$(attach_family!(@count $id)),*]));
            let mut entries = [attach($decl[0]); $decl.len()];
            let mut i = 1;
            while i < entries.len() { entries[i] = attach($decl[i]); i += 1; }
            entries
        };
        pub(super) const FAMILY: super::Family = super::Family { code: $code, entries: &ENTRIES };
    };
    (@count $id:ident) => { () };
}

macro_rules! attach_eager_family {
    (code: $code:expr; declarations: $decl:path; $($id:ident => $kernel:ident;)*) => {
        attach_family! { code: $code; declarations: $decl; $($id => Eager($kernel);)* }
    };
}

/// Attaches executable kernels to declarations owned by the shared data crate.
macro_rules! ported_shared_family {
    (code: $code:expr; declarations: $decl:path; $(
        $member:literal $name:ident $(=> $resume:path;)? $(|$s:ident, $a:ident, $sv:ident| $body:block)?
    )*) => {
        const fn attach(data: calc_catalogue::WorksheetDeclaration) -> super::CatalogueEntry {
            let kernel = match data.id.raw() {
                $(x if x == super::FunctionId::new($code, $member).raw() => ported_shared_family!(@kernel $name $(=> $resume)?),)*
                _ => panic!("declaration has no attached kernel or refusal"),
            };
            super::CatalogueEntry {
                id: data.id, spelling: data.spelling, notation: data.notation, kind: data.kind,
                availability: data.availability, arity: data.arity, groups: data.groups, parameters: data.parameters,
                result: data.result, demand: data.demand, traits: data.traits, kernel,
            }
        }
        const ENTRIES: [super::CatalogueEntry; $decl.len()] = {
            assert!($decl.len() == <[()]>::len(&[$(ported_shared_family!(@count $member)),*]));
            let mut entries = [attach($decl[0]); $decl.len()];
            let mut i = 1;
            while i < entries.len() { entries[i] = attach($decl[i]); i += 1; }
            entries
        };
        pub(super) const FAMILY: super::Family = super::Family { code: $code, entries: &ENTRIES };
        $(ported_shared_family!(@define $decl, $code, $member, $name $(=> $resume)? $(|$s, $a, $sv| $body)?);)*
    };
    (@kernel $name:ident) => { super::Kernel::Eager($name) };
    (@kernel $name:ident => $resume:path) => { super::Kernel::Resumable($name) };
    (@define $decl:path, $code:expr, $member:literal, $name:ident => $resume:path) => {
        fn $name(arguments: &[crate::value::CalcValue], services: &mut crate::call::EvalServices<'_>)
            -> Result<Box<dyn crate::call::KernelTask>, crate::call::FunctionFault> {
            let site = crate::kernel::Site::new(super::FunctionId::new($code, $member), services);
            let outcome = (|| {
                const DECLARATION: calc_catalogue::DeclarationRef = calc_catalogue::DeclarationRef::Worksheet(
                    &calc_catalogue::ported::find($decl, super::FunctionId::new($code, $member)),
                );
                super::kit::scalars(&site, arguments, DECLARATION)?;
                site.binary64()?;
                $resume(&site, arguments, services)
            })();
            match outcome {
                Ok(task) => Ok(task),
                Err(crate::kernel::Exit::Error(code)) => Ok(Box::new(crate::call::ReadyTask(Some(crate::value::CalcValue::error(code))))),
                Err(crate::kernel::Exit::Fault(fault)) => Err(fault),
            }
        }
    };
    (@define $decl:path, $code:expr, $member:literal, $name:ident |$s:ident, $a:ident, $sv:ident| $body:block) => {
        fn $name(arguments: &[crate::value::CalcValue], services: &mut crate::call::EvalServices<'_>)
            -> Result<crate::value::CalcValue, crate::call::FunctionFault> {
            #[allow(unused_variables)]
            fn body($s: &crate::kernel::Site<'_>, $a: &[crate::value::CalcValue], $sv: &mut crate::call::EvalServices<'_>)
                -> crate::kernel::Step<crate::value::CalcValue> {
                const DECLARATION: calc_catalogue::DeclarationRef = calc_catalogue::DeclarationRef::Worksheet(
                    &calc_catalogue::ported::find($decl, super::FunctionId::new($code, $member)),
                );
                super::kit::scalars($s, $a, DECLARATION)?;
                $s.binary64()?;
                $body
            }
            let site = crate::kernel::Site::new(super::FunctionId::new($code, $member), services);
            crate::kernel::Site::finish(body(&site, arguments, services))
        }
    };
    (@count $member:literal) => { () };
}

/// Refuses an array given to a value parameter: the call would lift over its elements.
pub(super) fn scalars(
    site: &Site<'_>,
    arguments: &[CalcValue],
    declaration: DeclarationRef,
) -> Step<()> {
    for (index, argument) in arguments.iter().enumerate() {
        if matches!(argument.core_ref(), CoreRef::Array(_))
            && declaration.parameter(index).map(|p| p.class) == Some(ParameterClass::Value)
        {
            return Err(site.not_modelled(Some(index)));
        }
    }
    Ok(())
}

/// Argument `index` as a number, through worksheet number coercion.
pub(super) fn num(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<f64> {
    site.number_argument(index, &arguments[index])
}

/// Argument `index` as a number, as [`num`] reads it, except that a number past the double range
/// is handed on as the NaN it is stored as rather than stopping the read, for a kernel whose own
/// rule decides it: an error in a later argument still decides, and the kernel's arithmetic or
/// domain check gives Excel's answer (Excel 16.0.20625, sweep280 stats overflow, B1 =
/// ROUND(8E+307*2,-308): `=QUARTILE(VSTACK(1,NA()),B1)` is #N/A and `=QUARTILE({1;2;3},B1)`
/// #NUM!, `=Z.TEST({1;2;3},B1)` 0.5, `=FVSCHEDULE(B1,{0.1;0.2})` 0).
pub(super) fn num_as_stored(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<f64> {
    value_as_stored(site, index, &arguments[index])
}

/// Numbers a call has read and not judged. Excel converts the arguments of a call in turn, and the
/// first that is an error or does not convert is the result; a number past the double range
/// converts like any other and is judged only when every argument has been read, so an error, text
/// or logical in a later argument decides first (Excel 16.0.20625, sweep280 dist r12 OVF1, C3 =
/// ROUND(8E+307*2,-308), C4 its negative: `=LOGNORM.DIST(2,C3,1,NA())` #N/A,
/// `=WEIBULL(C4,1,1,"text")` #VALUE!, `=BESSELY(C3,TRUE)` #VALUE!, and either sign in any numeric
/// argument with the others valid #NUM!). The numbers come out by [`Read::judged`], the ordinary
/// rule, or by [`Read::stored`] for a function that itself decides what such a number does.
#[derive(Clone, Copy, Debug)]
#[must_use]
pub(super) struct Read<const N: usize>([f64; N]);

impl<const N: usize> Read<N> {
    /// The numbers, once every argument of the call has been read: one past the double range is
    /// #NUM!.
    pub(super) fn judged(self) -> Step<[f64; N]> {
        self.judged_as(WorksheetErrorCode::Num)
    }

    /// The numbers, as [`Read::judged`] gives them, for a function that answers a number past the
    /// double range with `code`.
    pub(super) fn judged_as(self, code: WorksheetErrorCode) -> Step<[f64; N]> {
        // No reader admits another NaN ([`value_as_stored`]).
        if self.0.iter().any(|n| n.is_nan()) { fail(code) } else { Ok(self.0) }
    }

    /// The numbers with one past the double range as the NaN it is stored as, for a kernel whose
    /// own steps give Excel's answer for it.
    pub(super) fn stored(self) -> [f64; N] {
        self.0
    }

    /// The last `M` of the numbers, for a function that judges only those.
    pub(super) fn last<const M: usize>(self) -> Read<M> {
        const { assert!(M <= N) };
        Read(std::array::from_fn(|i| self.0[N - M + i]))
    }
}

/// The first `N` arguments, read in turn.
pub(super) fn read<const N: usize>(site: &Site<'_>, arguments: &[CalcValue]) -> Step<Read<N>> {
    read_each(site, arguments, |_| Ok(()))
}

/// The first `N` arguments, read in turn, each admitted by `admit` just before it converts.
pub(super) fn read_each<const N: usize>(
    site: &Site<'_>,
    arguments: &[CalcValue],
    admit: impl Fn(&CalcValue) -> Step<()>,
) -> Step<Read<N>> {
    read_from(site, arguments, 0, admit)
}

/// [`read_each`] for the `N` arguments from `from` on.
pub(super) fn read_from<const N: usize>(
    site: &Site<'_>,
    arguments: &[CalcValue],
    from: usize,
    admit: impl Fn(&CalcValue) -> Step<()>,
) -> Step<Read<N>> {
    let mut found = [0.0; N];
    for (offset, slot) in found.iter_mut().enumerate() {
        admit(&arguments[from + offset])?;
        *slot = num_as_stored(site, arguments, from + offset)?;
    }
    Ok(Read(found))
}

/// The arguments from `from` on, read in turn, each its default when the call does not reach it or
/// leaves it empty (`f(1,)`).
pub(super) fn read_given<const N: usize>(
    site: &Site<'_>,
    arguments: &[CalcValue],
    from: usize,
    defaults: [f64; N],
) -> Step<Read<N>> {
    read_where(site, arguments, from, defaults, given)
}

/// The arguments from `from` on, read in turn, each its default when the call does not reach it;
/// one the call leaves empty (`f(1,)`) is read as 0, as coercion reads it.
pub(super) fn read_opt<const N: usize>(
    site: &Site<'_>,
    arguments: &[CalcValue],
    from: usize,
    defaults: [f64; N],
) -> Step<Read<N>> {
    read_where(site, arguments, from, defaults, |arguments, index| index < arguments.len())
}

fn read_where<const N: usize>(
    site: &Site<'_>,
    arguments: &[CalcValue],
    from: usize,
    defaults: [f64; N],
    reached: impl Fn(&[CalcValue], usize) -> bool,
) -> Step<Read<N>> {
    let mut found = defaults;
    for (offset, slot) in found.iter_mut().enumerate() {
        if reached(arguments, from + offset) {
            *slot = num_as_stored(site, arguments, from + offset)?;
        }
    }
    Ok(Read(found))
}

/// A value of argument `index` (the argument itself or a value it holds) as [`num_as_stored`]
/// reads an argument (Excel 16.0.20625, sweep280 stats overflow: `=GCD(VSTACK(B1,"x",2))` and
/// `=MULTINOMIAL(B1,"x")` are #VALUE!, `=GCD(B1,1)` #NUM!).
pub(super) fn value_as_stored(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<f64> {
    site.number_as_stored(index, value)
}

/// A kind check for positions whose recorded numeric admission excludes logicals.
/// The caller keeps its existing number, blank, missing and error readers.
pub(super) fn reject_logical(value: &CalcValue) -> Step<()> {
    if matches!(value.core_ref(), CoreRef::Logical(_)) {
        fail(WorksheetErrorCode::Value)
    } else {
        Ok(())
    }
}

/// Number coercion at a position whose measured admission excludes logicals.
pub(super) fn num_without_logical(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
) -> Step<f64> {
    reject_logical(&arguments[index])?;
    num(site, arguments, index)
}

/// Validate a date argument before reading the next argument. Negative fractions are
/// rejected before truncation; the existing calendar validator supplies the upper bound.
pub(super) fn checked_date_serial(serial: f64) -> Step<f64> {
    if serial < 0.0 {
        return fail(WorksheetErrorCode::Num);
    }
    crate::ported::date_kernels::serial_from_number(serial).map_err(Exit::Error)?;
    Ok(serial)
}

/// Number coercion for a kernel that implements its own measured subnormal input policy.
/// Keep the ordinary coercions and refusals for every other kind of value.
pub(super) fn num_with_subnormal(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
) -> Step<f64> {
    match arguments[index].core_ref() {
        CoreRef::Number(n) if n.is_subnormal() => Ok(n),
        _ => num(site, arguments, index),
    }
}

/// Whether `x`'s high 16 bits are zero (`0x0000_0000_0000_0000..=0x0000_ffff_ffff_ffff`), i.e.,
/// `+0.0` or a positive subnormal strictly below `2^-1026`.
///
/// Measured on Excel 16.0.20625.20142 (AMD Ryzen 7 4800H; `docs/semantics/numbers-at-the-edges.md`,
/// `dc-ddpgx`, `dc-ftmyh`, `dc-qxb8i`, `dc-scgtl`, `dc-tfoh7`, `dc-60yms`): unary minus, SIGN,
/// POWER, ATAN2, TEXT section selection and comparison against blank cells all transition between
/// `0x0000_ffff_ffff_ffff` and `0x0001_0000_0000_0000` (`2^-1026`), while negative subnormals
/// have their sign bit set in the top 16 bits and never match this predicate.
pub(crate) fn excel_hi16_zero(x: f64) -> bool {
    (x.to_bits() >> 48) == 0
}

/// Argument `index` as a number, or `default` when the call does not reach it. An argument the
/// call leaves empty (`f(1,)`) is read as 0, as coercion reads it.
pub(super) fn opt(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    default: f64,
) -> Step<f64> {
    if index < arguments.len() {
        num(site, arguments, index)
    } else {
        Ok(default)
    }
}

/// Whether argument `index` was supplied and not left empty.
pub(super) fn given(arguments: &[CalcValue], index: usize) -> bool {
    arguments
        .get(index)
        .is_some_and(|value| !value.is_missing())
}

/// Argument `index` as a logical, through worksheet logical coercion.
pub(super) fn flag(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<bool> {
    site.argument(index, coerce::logical(&arguments[index]))
}

/// Argument `index` as a logical, or `default` when the call does not reach it.
pub(super) fn opt_flag(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    default: bool,
) -> Step<bool> {
    if index < arguments.len() {
        flag(site, arguments, index)
    } else {
        Ok(default)
    }
}

/// Argument `index` as text, through worksheet text coercion. Text that is not valid UTF-16 is
/// refused, since the ported kernels read Rust strings.
pub(super) fn text(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<String> {
    let units = site.argument(index, coerce::text(&arguments[index]))?;
    String::from_utf16(&units).map_err(|_| site.not_modelled(Some(index)))
}

/// Argument `index` as text for a reader of numerals (the radix, ROMAN's inverse ARABIC and the
/// complex-number functions), which reads ASCII: half a surrogate pair is a character that no
/// numeral holds, read as U+FFFD, so the text is no numeral (Excel 16.0.20625, sweep280 whole r7
/// bits1, C1 and C2 the halves of U+1F600 by MIDB: HEX2DEC(C1), BIN2OCT(C1,4), IMABS(C1) and
/// IMSUM("1+i",C2) are #NUM!, ARABIC(C1) and COMPLEX(1,2,C2) #VALUE!).
pub(super) fn numeral_text(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<String> {
    Ok(String::from_utf16_lossy(text_arg(site, arguments, index)?.utf16_code_units()))
}

/// Argument `index` as Excel text (UTF-16 code units, any), through worksheet text coercion: for
/// the ported text kernels, which read [`ExcelText`] rather than Rust strings.
pub(super) fn text_arg(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<ExcelText> {
    let units = site.argument(index, coerce::text(&arguments[index]))?;
    Ok(ExcelText::from_utf16_code_units(units.into_owned()))
}

/// A ported kernel's number result: its worksheet error, or the number published by the number
/// rule (non-finite is #NUM!, a subnormal is refused).
pub(super) fn out(site: &Site<'_>, result: Result<f64, WorksheetErrorCode>) -> Step<CalcValue> {
    match result {
        Ok(n) => site.number(n),
        Err(code) => Err(Exit::Error(code)),
    }
}

/// Publish a kernel's measured subnormal result as a number; other outcomes use `out`.
/// The caller still runs the family's numeric-mode check before calculating.
pub(super) fn out_with_subnormal(
    site: &Site<'_>,
    result: Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    match result {
        Ok(n) if n.is_subnormal() => Ok(CalcValue::number(n)),
        other => out(site, other),
    }
}

/// A number the function chose from its arguments rather than computed (an order statistic, a
/// product of one factor, a determinant of one cell), published as it was read: a subnormal as it
/// is, and a NaN, which can only be a number past the double range that a reader handed on
/// ([`aggregate::number_of`], [`grid_number`]; no reader admits another), with that mark again.
pub(super) fn out_chosen(site: &Site<'_>, n: f64) -> Step<CalcValue> {
    match CalcValue::excel_overflow_number(n) {
        Some(overflow) => Ok(overflow),
        None => out_with_subnormal(site, Ok(n)),
    }
}

/// Publish a kernel's subnormal result as +0, as Excel's multiplication and division do
/// (NUM.SUBNORMAL.PRODUCT-ORDER); other outcomes use `out`. Measured for SINH, TANH, ACCRINTM,
/// DOLLARDE, DOLLARFR, RECEIVED and TBILLEQ (Excel 16.0.20625.20142, na5 sweep1).
pub(super) fn out_flushing_subnormal(
    site: &Site<'_>,
    result: Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    match result {
        Ok(n) if n.is_subnormal() => Ok(CalcValue::number(0.0)),
        other => out(site, other),
    }
}

/// A ported kernel's text result.
pub(super) fn out_text(result: Result<ExcelText, WorksheetErrorCode>) -> Step<CalcValue> {
    result.map(CalcValue::text).map_err(Exit::Error)
}

/// Text as a worksheet value.
pub(super) fn text_value(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

/// A worksheet error as a step.
pub(super) fn fail<T>(code: WorksheetErrorCode) -> Step<T> {
    Err(Exit::Error(code))
}

/// A formed scalar error, preserving the distinction from a callable or a held array/reference
/// error. The caller decides where this error precedes its own argument validation.
pub(super) fn scalar_error(value: &CalcValue) -> Step<()> {
    match value.core_ref() {
        CoreRef::Error(code) if value.callable_value().is_none() => fail(code),
        _ => Ok(()),
    }
}

/// A matrix result as an array value; each element is published by the number rule.
pub(super) fn out_matrix(site: &Site<'_>, rows: &[Vec<f64>]) -> Step<CalcValue> {
    let mut cells = Vec::with_capacity(rows.len());
    for row in rows {
        let mut out_row = Vec::with_capacity(row.len());
        for &n in row {
            out_row.push(match site.number(n) {
                Ok(value) => value,
                Err(Exit::Error(code)) => CalcValue::error(code),
                Err(fault) => return Err(fault),
            });
        }
        cells.push(out_row);
    }
    CalcArray::from_rows(cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

/// The numbers the arguments `from..` give an aggregate that reads held values by `held`, in the
/// reading order: a direct argument through number coercion, a held value as the aggregate rule
/// says (see the aggregate family). The first error is the result.
pub(super) fn numbers(
    site: &Site<'_>,
    arguments: &[CalcValue],
    from: usize,
    to: usize,
    services: &mut EvalServices<'_>,
    held: Held,
) -> Step<Vec<f64>> {
    let mut found = Vec::new();
    aggregate::each_number(site, &arguments[from..to], services, held, &mut |n| {
        found.push(n);
        Ok(())
    })?;
    Ok(found)
}

/// Every value of the arguments `from..to` in the reading order, with whether it is held (a cell
/// of a reference or an element of an array) or direct.
pub(super) fn values(
    site: &Site<'_>,
    arguments: &[CalcValue],
    from: usize,
    to: usize,
    services: &mut EvalServices<'_>,
    visit: &mut dyn FnMut(bool, &CalcValue) -> Step<()>,
) -> Step<()> {
    aggregate::each_value(
        site,
        &arguments[from..to],
        services,
        &mut |_, origin, value| visit(origin != Origin::Direct, value),
    )
}

/// The most cells [`grid`] reads into memory, sixteen whole columns; a larger one is refused as
/// not modelled. A 32-bit program (the web page) has room for four columns.
pub(super) const GRID_LIMIT: u64 = if cfg!(target_pointer_width = "64") { 1 << 24 } else { 1 << 22 };

/// The most cells a matrix built from a size alone (MUNIT) holds in memory: this engine's budget,
/// two GiB of cells on a 64-bit program, the web page's [`GRID_LIMIT`]. Excel has no bound of its
/// own (`=ROWS(MUNIT(4097))` is 4097, past [`GRID_LIMIT`]); a larger matrix is refused as not
/// modelled.
pub(super) const BUILT_LIMIT: u64 = if cfg!(target_pointer_width = "64") { 1 << 25 } else { GRID_LIMIT };

/// One argument as a dense rectangle in row-major order: a reference of one area (a blank cell
/// is Empty), an array, or a single value as 1 by 1. A LAMBDA given there is the one-element
/// array holding it, and that element reads as #VALUE! (Excel 16.0.20625, lane cf-stats:
/// `=CORREL(LAMBDA(x,x),{1;2;3})` is #N/A as `=CORREL({#VALUE!},{1;2;3})` is, and
/// `=CORREL(LAMBDA(x,x),5)`, `=MDETERM(LAMBDA(x,x))` and `=T.TEST(LAMBDA(x,x),{1;2;3},2,2)` are
/// #VALUE!). A reference of several areas is no rectangle: #VALUE! (`=CORREL((A1,B1),{1;2})`,
/// `=MMULT((A1,B1),{1;2})`, `=MDETERM((A1,B1))`).
pub(super) struct Grid {
    pub(super) rows: usize,
    pub(super) cols: usize,
    pub(super) cells: Vec<CalcValue>,
    /// Whether the cells come from a reference or an array, rather than a single direct value.
    pub(super) held: bool,
}

/// Whether `value` is a reference of several areas on one sheet, a union such as (A1:A2,B1:B3);
/// a 3-D reference, whose areas lie on several sheets, is not one.
pub(super) fn is_union(value: &CalcValue) -> bool {
    matches!(value.core_ref(), CoreRef::Reference(reference)
        if reference.areas().len() > 1 && !reference.spans_sheets())
}

/// How the function at `site` reads the cells of its ranges ([`calc_catalogue::CellReading`]).
pub(super) fn reading(site: &Site<'_>) -> calc_catalogue::CellReading {
    calc_catalogue::declaration(site.id()).map_or(calc_catalogue::CellReading::Whole, |entry| entry.traits().reading)
}

/// Whether a function that reads in turn or in pairs stops at `cell`: an error ends its reading.
fn ends_reading(site: &Site<'_>, cell: &CalcValue) -> bool {
    reading(site) != calc_catalogue::CellReading::Whole && matches!(cell.core_ref(), CoreRef::Error(_))
}

pub(super) fn grid(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<Grid> {
    grid_until(site, arguments, index, services, &mut |cell| ends_reading(site, cell))
}

/// [`grid`] of an argument whose range is read row by row only as far as the first cell for which
/// `ends` holds ([`calc_catalogue::CellReading`]): the function's answer comes from that cell, so
/// the cells after it are never used, and they are given as it. An array or a single value is
/// whole, as it was worked out before the call.
pub(super) fn grid_until(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
    ends: &mut dyn FnMut(&CalcValue) -> bool,
) -> Step<Grid> {
    let (mut g, stop) = grid_part(site, arguments, index, services, u64::MAX, ends)?;
    if let Some(at) = stop {
        let last = g.cells[at].clone();
        g.cells[at + 1..].fill(last);
    }
    Ok(g)
}

/// The cells of argument `index` as [`grid`] holds them, a range's read row by row up to the
/// first cell for which `ends` holds, whose place is also returned, and no further than its first
/// `limit` cells ([`held_part`]). The cells not read are blank.
fn grid_part(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
    limit: u64,
    ends: &mut dyn FnMut(&CalcValue) -> bool,
) -> Step<(Grid, Option<usize>)> {
    let argument = &arguments[index];
    match argument.core_ref() {
        CoreRef::Reference(reference) => {
            let [area] = reference.areas() else {
                return fail(WorksheetErrorCode::Value);
            };
            if area.cell_count() > GRID_LIMIT {
                return Err(site.not_modelled(Some(index)));
            }
            let (held, stop) = held_part(site, arguments, index, services, limit, ends)?;
            let mut cells = vec![CalcValue::empty(); held.count as usize];
            for (at, value) in held.cells {
                cells[at as usize] = value;
            }
            Ok((Grid { rows: held.rows as usize, cols: held.cols as usize, cells, held: true }, stop.map(|at| at as usize)))
        }
        CoreRef::Array(array) => {
            let shape = array.shape();
            Ok((Grid {
                rows: shape.rows,
                cols: shape.cols,
                // A LAMBDA an array holds is #VALUE! read as a value, as one given directly is
                // below (Excel 16.0.20625, sweep280 heldlam: SUM, GCD, MMULT, NPV and CONCAT of
                // HSTACK(LAMBDA(x,x),1) are #VALUE!).
                cells: array.iter_row_major().map(|cell| match cell.callable_value() {
                    Some(_) => CalcValue::error(WorksheetErrorCode::Value),
                    None => cell.clone(),
                }).collect(),
                held: true,
            }, None))
        }
        _ if argument.callable_value().is_some() => Ok((Grid {
            rows: 1,
            cols: 1,
            cells: vec![CalcValue::error(WorksheetErrorCode::Value)],
            held: true,
        }, None)),
        _ => Ok((Grid {
            rows: 1,
            cols: 1,
            cells: vec![argument.clone()],
            held: false,
        }, None)),
    }
}

/// The cell at row-major place `at` of argument `index`, read alone when the function comes to it:
/// a range's cell is read then and not before, so a function that walks two ranges in turn (XNPV,
/// XIRR) never reads a cell past the one that ends its walk, a formula not yet calculated or the
/// formula's own cell. An array's element is as [`grid`] holds it, a single value itself. A
/// reference of several areas is #VALUE!, as [`grid`] answers it.
pub(super) fn cell_at(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
    at: u64,
) -> Step<CalcValue> {
    use crate::value::{CellKey, GridArea, ReferenceLike};
    let argument = &arguments[index];
    match argument.core_ref() {
        CoreRef::Reference(reference) => {
            let [area] = reference.areas() else {
                return fail(WorksheetErrorCode::Value);
            };
            let cols = u64::from(area.column_count());
            let first = area.first();
            let key = CellKey::new(first.sheet(), first.row() + (at / cols) as u32, first.column() + (at % cols) as u32)
                .expect("a cell of the area");
            let cell = ReferenceLike::area(GridArea::new(key, key).expect("one cell"));
            let mut value = CalcValue::empty();
            let cells = aggregate::reader(site, services, index)?;
            aggregate::read_reference(site, cells, &cell, index, &mut |_, _, read| {
                value = read.clone();
                Ok(())
            })?;
            Ok(value)
        }
        CoreRef::Array(array) => {
            let cell = array.iter_row_major().as_slice().get(at as usize).cloned().unwrap_or_else(CalcValue::empty);
            Ok(match cell.callable_value() {
                Some(_) => CalcValue::error(WorksheetErrorCode::Value),
                None => cell,
            })
        }
        _ if argument.callable_value().is_some() => Ok(CalcValue::error(WorksheetErrorCode::Value)),
        _ => Ok(argument.clone()),
    }
}

/// The areas, at most two, that hold the first `count` cells of `area` in row-major order: the
/// whole rows, then the start of the next row.
fn leading_areas(area: crate::value::GridArea, count: u64) -> Vec<crate::value::GridArea> {
    use crate::value::{CellKey, GridArea};
    let cols = u64::from(area.column_count());
    let (rows, rest) = (count / cols, count % cols);
    let first = area.first();
    let cell = |row: u64, column: u64| {
        CellKey::new(first.sheet(), first.row() + row as u32, first.column() + column as u32)
            .expect("a cell of the area")
    };
    let mut parts = Vec::with_capacity(2);
    if rows > 0 {
        parts.push(GridArea::new(first, cell(rows - 1, cols - 1)).expect("whole rows of the area"));
    }
    if rest > 0 {
        parts.push(GridArea::new(cell(rows, 0), cell(rows, rest - 1)).expect("the start of a row"));
    }
    parts
}

/// The number of cells argument `index` gives as [`grid`] and [`held_cells`] hold it, read from
/// its shape alone: a reference of several areas is #VALUE!, as both answer it.
pub(super) fn cell_count(arguments: &[CalcValue], index: usize) -> Step<u64> {
    match arguments[index].core_ref() {
        CoreRef::Reference(reference) => match reference.areas() {
            [area] => Ok(area.cell_count()),
            _ => fail(WorksheetErrorCode::Value),
        },
        CoreRef::Array(array) if arguments[index].callable_value().is_none() => Ok(array.cell_count() as u64),
        _ => Ok(1),
    }
}

/// [`grid`] of an argument whose blank rows below the last held cell count for no more than
/// `blank` of them (UNIQUE, the database functions): a reference is read down to there only, so
/// whole columns cost what they hold. Also the number of rows down to the last held cell (1 when
/// there is none), or every row for a value which is no reference of one area.
pub(super) fn used_grid(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    blank: usize,
    services: &mut EvalServices<'_>,
) -> Step<(Grid, usize)> {
    let CoreRef::Reference(reference) = arguments[index].core_ref() else {
        let grid = grid(site, arguments, index, services)?;
        let rows = grid.rows;
        return Ok((grid, rows));
    };
    let [area] = reference.areas() else {
        return fail(WorksheetErrorCode::Value);
    };
    let first = area.first();
    let cols = area.column_count() as usize;
    let mut held = Vec::new();
    let reader = aggregate::reader(site, services, index)?;
    aggregate::read_reference(site, reader, reference, index, &mut |_, key, value| {
        // A reader may show the blank cells too.
        if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
            held.push((
                (key.row() - first.row()) as usize,
                (key.column() - first.column()) as usize,
                value.clone(),
            ));
        }
        Ok(())
    })?;
    let held_rows = held.iter().map(|(row, _, _)| row + 1).max().unwrap_or(1);
    let rows = (held_rows + blank).min(area.row_count() as usize);
    if (rows * cols) as u64 > GRID_LIMIT {
        return Err(site.not_modelled(Some(index)));
    }
    let mut cells = vec![CalcValue::empty(); rows * cols];
    for (row, column, value) in held {
        cells[row * cols + column] = value;
    }
    Ok((
        Grid {
            rows,
            cols,
            cells,
            held: true,
        },
        held_rows,
    ))
}

/// A reference read as a formula's result reads it: one cell gives its value (a blank cell 0),
/// more cells an array of their values with blanks kept, several areas #VALUE!. Any other value
/// is returned as it is. TRANSPOSE's argument and FILTER's if_empty are read this way (Excel
/// 16.0.20625, lookup r3b, 2026-12-17: `=TYPE(FILTER(A1:B3,{0;0;0},D1))` over a blank D1 is 1 and
/// `=FILTER(A1:B3,{0;0;0},D1)&"|"` "0|", `=FILTER(A1:B3,{0;0;0},D1:D2)&"|"` {"|";"|"},
/// `=TRANSPOSE(A2:A3)&"|"` over a blank and #DIV/0! {"|",#DIV/0!}).
pub(super) fn as_result(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    if arguments[index].as_reference().is_none() {
        return Ok(arguments[index].clone());
    }
    let g = grid(site, arguments, index, services)?;
    if let [cell] = &g.cells[..] {
        return Ok(if cell.is_empty() { CalcValue::number(0.0) } else { cell.clone() });
    }
    let shape = ArrayShape { rows: g.rows, cols: g.cols };
    CalcArray::new(shape, g.cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(Some(index)))
}

/// An argument's cells in row-major order as they are held: each held cell with its place among
/// the `count` cells of its `rows` by `cols` rectangle, every place missing from `cells` a blank
/// cell. A function that reads in turn ([`calc_catalogue::CellReading`]) reads a range up to its
/// first error, the last cell held. A reference of one area is read through the cells the sheet
/// holds, however large it is (Excel 16.0.20625, 2026-12-16, sweep280 text/neon-6ecb4ee1e.txt:
/// CONCAT(H:L) and TEXTJOIN(",",TRUE,H:L) are "x" with "x" in H1; stats r4 wide.txt: over 1, 2, 4
/// in AE1:AE3 and 3, 5, 10 in AV1:AV3, `=SUMXMY2(AE:AU,AV:BL)` is 49, `=CORREL(AE:AU,AV:BL)`
/// 0.9986254289035241, `=MDETERM(AE:AU)` #VALUE! and `=SUMXMY2(AE:AU,AV:AV)` #N/A); anything else
/// is its [`grid`].
pub(super) struct HeldCells {
    pub(super) rows: u64,
    pub(super) cols: u64,
    pub(super) count: u64,
    pub(super) cells: Vec<(u64, CalcValue)>,
}

pub(super) fn held_cells(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<HeldCells> {
    held_until(site, arguments, index, services, &mut |cell| ends_reading(site, cell))
}

/// [`held_cells`] of an argument whose range is read row by row only as far as the first cell for
/// which `ends` holds, as [`grid_until`] reads it.
pub(super) fn held_until(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
    ends: &mut dyn FnMut(&CalcValue) -> bool,
) -> Step<HeldCells> {
    held_part(site, arguments, index, services, u64::MAX, ends).map(|(held, _)| held)
}

/// The one reader of the cells of a range: argument `index`'s held cells read row by row up to the
/// first cell for which `ends` holds, whose place is also returned, and no further than its first
/// `limit` cells. The reading ends there, so a later cell, a formula not yet calculated or the
/// formula's own cell, is never read. Anything but a reference of one area is its [`grid`], whole.
fn held_part(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
    limit: u64,
    ends: &mut dyn FnMut(&CalcValue) -> bool,
) -> Step<(HeldCells, Option<u64>)> {
    if let CoreRef::Reference(reference) = arguments[index].core_ref()
        && let [area] = reference.areas()
    {
        let first = area.first();
        let (rows, cols) = (u64::from(area.row_count()), u64::from(area.column_count()));
        let count = rows * cols;
        let parts = if limit >= count { vec![*area] } else { leading_areas(*area, limit) };
        let mut cells = Vec::new();
        let mut stop = None;
        let cells_reader = aggregate::reader(site, services, index)?;
        for part in parts {
            let part = crate::value::ReferenceLike::area(part);
            let read = aggregate::read_reference(site, cells_reader, &part, index, &mut |_, key, value| {
                let at = u64::from(key.row() - first.row()) * cols + u64::from(key.column() - first.column());
                cells.push((at, value.clone()));
                if ends(value) {
                    stop = Some(at);
                    // Ends the reading; the place says it was not a failure.
                    return fail(WorksheetErrorCode::Null);
                }
                Ok(())
            });
            match (read, stop) {
                (_, Some(_)) => break,
                (read, None) => read?,
            }
        }
        cells.sort_by_key(|(at, _)| *at);
        return Ok((HeldCells { rows, cols, count, cells }, stop));
    }
    let (g, stop) = grid_part(site, arguments, index, services, limit, ends)?;
    let (rows, cols) = (g.rows as u64, g.cols as u64);
    Ok((HeldCells { rows, cols, count: rows * cols, cells: (0..).zip(g.cells).collect() }, stop.map(|at| at as u64)))
}

/// The number a cell of a [`Grid`] holds for a numeric-array rule: a number as it is, an error
/// as itself, a reference or an array an array holds as an element #NUM!, anything else `None`
/// (Excel 16.0.20625, sweep280 stats r11 s06 and s06b, G = GROUPBY({"a";"b"},{1;2},LAMBDA(x,x),0,0),
/// whose values are arrays: `=COVAR(G,{1,2;3,4})`, COVARIANCE.P, COVARIANCE.S, STEYX, SLOPE
/// and `=COVAR(G,{1,#N/A;3,4})` are #NUM!, `=COVAR(G,{#N/A,2;3,4})` #N/A; with
/// LAMBDA(x,SUM(x)) COVAR is 0.5). A direct
/// (non-held) value goes through number coercion. A number past the double range is a number, held
/// or direct, handed on as the NaN it is stored as, as the aggregates read it
/// ([`aggregate::number_of`]): the function that uses it decides.
pub(super) fn grid_number(
    site: &Site<'_>,
    index: usize,
    held: bool,
    value: &CalcValue,
) -> Step<Option<f64>> {
    if value.is_excel_overflow() {
        return Ok(value.as_number());
    }
    if !held {
        return site.number_argument(index, value).map(Some);
    }
    match value.core_ref() {
        CoreRef::Number(n) => site.argument(index, coerce::operand(n)).map(Some),
        CoreRef::Error(code) => Err(Exit::Error(code)),
        CoreRef::Reference(_) | CoreRef::Array(_) => Err(Exit::Error(WorksheetErrorCode::Num)),
        _ => Ok(None),
    }
}

/// The arguments that take an array, read in formula order before any cell of a range or an
/// element of an array (the paired statistics, the SUMX functions and the matrix functions): a
/// direct error is the result, and so is #VALUE! for an argument left out, a reference of several
/// areas, or a reference to one empty cell (unlike an empty element inside a larger range or an
/// array). A LAMBDA there is an array ([`grid`]) and waits for its element to be read. Excel
/// 16.0.20625 (lane cf-stats, 2026-12-16): `=CORREL(,#N/A)`, `=CORREL((A1:A2,B1:B3),#N/A)`,
/// `=CORREL(,{1;#N/A})`, `=SUMXMY2(5,)` and `=MMULT(,5)` are #VALUE!; `=CORREL(#N/A,)`,
/// `=CORREL(#N/A,(A1:A2,B1:B3))` and `=MMULT(LAMBDA(x,x),#N/A)` are #N/A.
pub(super) fn arrays_first(
    site: &Site<'_>,
    arguments: &[CalcValue],
    indices: &[usize],
    services: &mut EvalServices<'_>,
) -> Step<()> {
    for &index in indices {
        let argument = &arguments[index];
        if argument.callable_value().is_some() {
            continue;
        }
        match argument.core_ref() {
            CoreRef::Missing => return fail(WorksheetErrorCode::Value),
            CoreRef::Reference(reference) => {
                let [area] = reference.areas() else { return fail(WorksheetErrorCode::Value) };
                if area.cell_count() != 1 { continue; }
                let cell = grid(site, arguments, index, services)?;
                match cell.cells[0].core_ref() {
                    CoreRef::Empty | CoreRef::Missing => return fail(WorksheetErrorCode::Value),
                    CoreRef::Error(code) => return fail(code),
                    _ => {}
                }
            }
            CoreRef::Error(code) => return fail(code),
            _ => {}
        }
    }
    Ok(())
}

/// An error read from a cell of a sample as the paired statistics, F, t and chi-square tests and SUMX..2 family
/// answer it: #NULL! becomes #NUM!, any other error stays (dc-17g7o, Excel 16.0.20625,
/// Touchstone 2026-12-12: INTERCEPT, SLOPE, RSQ, PEARSON, CORREL, COVAR, COVARIANCE.P/S, STEYX,
/// FORECAST.LINEAR and SUMXMY2 over a #NULL! cell or array element are #NUM!, the first error in
/// reading order deciding; #DIV/0!, #VALUE!, #REF!, #NAME?, #NUM! and #N/A stay; a #NULL! given
/// directly stays #NULL!, and SUMPRODUCT keeps it).
pub(super) fn paired_cell_error(exit: Exit) -> Exit {
    match exit {
        Exit::Error(WorksheetErrorCode::Null) => Exit::Error(WorksheetErrorCode::Num),
        other => other,
    }
}

/// The pairs of numbers two arguments hold at the same positions, for the paired statistics:
/// arguments of different cell counts are #N/A; a position where either holds no number is
/// skipped, a number given directly included when the other is text or a logical; the first error in reading order
/// (the first argument's before the second's at a position) is the result.
///
/// A reference an array of references holds is #NUM! in the first argument and no number in the
/// second (Excel 16.0.20625, sweep280 stats r3 refarr1/refarr3/fu3, 3, 5, 8 in A1:A3:
/// `=CORREL(OFFSET(A1,{0;1;2},0),{1;2;4})` is #NUM! and `=CORREL({1;2;4},OFFSET(A1,{0;1;2},0))`
/// #DIV/0!, as are SLOPE, INTERCEPT, RSQ, PEARSON, COVAR, COVARIANCE.P/S, STEYX, FORECAST and the
/// paired T.TEST, while `=CORREL({1;2;4},{#NUM!;#NUM!;#NUM!})` is #NUM!;
/// `=FORECAST(2,{1;#N/A;4},OFFSET(A1,{0;1;2},0))` is #N/A and
/// `=FORECAST(2,OFFSET(A1,{0;1;2},0),{1;#N/A;4})` #NUM!). An array an array holds as an element
/// is read so too (sweep280 stats r11 s06b, G = GROUPBY({"a";"b"},{1;2},LAMBDA(x,x),0,0):
/// `=COVAR(G,{1,2;3,4})` is #NUM! and `=COVAR({1,2;3,4},G)`, CORREL, SLOPE, STEYX and
/// `=FORECAST(2,{1,2;3,4},G)` #DIV/0!).
pub(super) fn pairs(
    site: &Site<'_>,
    arguments: &[CalcValue],
    x: usize,
    y: usize,
    services: &mut EvalServices<'_>,
) -> Step<Vec<(f64, f64)>> {
    // Regression functions take known_y before known_x. Read errors in formula order
    // even though their kernels consume (x, y) pairs (dc-r9ddc).
    let first = x.min(y);
    let second = x.max(y);
    // The counts are compared before a cell is read. A function that reads in pairs
    // ([`calc_catalogue::CellReading::InPairs`]) reads both cells of a place before it looks at
    // either, so the second argument is read up to the place of the first's first error, where the
    // reading ends; the places are then taken in order, so the first error in reading order is the
    // result (Excel 16.0.20625, sweep280 stats r3 verify1: with 1, 2, #DIV/0! in B2:D2 and 4, 5 in
    // E2:F2, `=CORREL(B2:D2,E2:G2)` in G2 reads G2 and is circular; with 1, 2, 3 and 4, #DIV/0! it
    // is #DIV/0!). A place neither argument holds a cell at is a blank pair.
    if cell_count(arguments, first)? != cell_count(arguments, second)? {
        return fail(WorksheetErrorCode::NA);
    }
    let in_pairs = reading(site) == calc_catalogue::CellReading::InPairs;
    let mut error = |cell: &CalcValue| in_pairs && matches!(cell.core_ref(), CoreRef::Error(_));
    let (left, stop) = held_part(site, arguments, first, services, u64::MAX, &mut error)?;
    let limit = stop.map_or(u64::MAX, |at| at + 1);
    let (right, _) = held_part(site, arguments, second, services, limit, &mut error)?;
    let blank = CalcValue::empty();
    let (mut left, mut right) = (left.cells.iter().peekable(), right.cells.iter().peekable());
    let mut found = Vec::new();
    while let Some(at) = match (left.peek(), right.peek()) {
        (Some((l, _)), Some((r, _))) => Some(*l.min(r)),
        (Some((l, _)), None) => Some(*l),
        (None, Some((r, _))) => Some(*r),
        (None, None) => None,
    } {
        let a = left.next_if(|(place, _)| *place == at).map_or(&blank, |(_, cell)| cell);
        let b = right.next_if(|(place, _)| *place == at).map_or(&blank, |(_, cell)| cell);
        let a = grid_number(site, first, true, a)?;
        let b = match b.core_ref() {
            CoreRef::Reference(_) | CoreRef::Array(_) => None,
            _ => grid_number(site, second, true, b)?,
        };
        if let (Some(a), Some(b)) = (a, b) {
            found.push(if first == x { (a, b) } else { (b, a) });
        }
    }
    Ok(found)
}
