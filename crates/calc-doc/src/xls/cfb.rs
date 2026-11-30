//! The OLE compound file (MS-CFB) a legacy Excel workbook lives in, read by CalcVBA's
//! `calcvba-ovba` (the same container reader the VBA project uses).

pub(crate) use calcvba_ovba::cfb::{Compound, EntryKind, SIGNATURE, is_compound};
