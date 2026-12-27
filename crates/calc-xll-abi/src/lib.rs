//! Excel 12 ABI facts, written independently from documented layouts. No SDK source.
//! All pointer traversal is unsafe: an in-process XLL is trusted native code.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-xll-abi is native-only");

mod log;
mod screen;
mod value;
pub use calc_xll_values::*;
pub use log::{brief, log, log_is_on};
pub use screen::AddinScreen;
pub use value::{Arena, from_oper};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XlRef12 {
    pub row_first: i32,
    pub row_last: i32,
    pub col_first: i32,
    pub col_last: i32,
}

/// Flexible array: the allocation holds `count` rectangles, starting at offset four.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XlMRef12 {
    pub count: u16,
    pub rectangles: [XlRef12; 1],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XlSRef12 {
    pub count: u16,
    pub rectangle: XlRef12,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XlReference12 {
    pub table: *mut XlMRef12,
    pub sheet: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XlArray12 {
    pub values: *mut XlOper12,
    pub rows: i32,
    pub columns: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XlBigData {
    pub data: *mut u8,
    pub byte_count: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union XlValue12 {
    pub number: f64,
    pub string: *mut u16,
    pub integer: i32,
    pub array: XlArray12,
    pub reference: XlReference12,
    pub single_reference: XlSRef12,
    pub big_data: XlBigData,
    pub storage: [u8; 24],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XlOper12 {
    pub value: XlValue12,
    pub xltype: u32,
}

impl Default for XlOper12 {
    fn default() -> Self {
        Self {
            value: XlValue12 { storage: [0; 24] },
            xltype: XL_NIL,
        }
    }
}
impl XlOper12 {
    pub fn number(number: f64) -> Self {
        Self {
            value: XlValue12 { number },
            xltype: XL_NUM,
        }
    }
    pub fn integer(integer: i32) -> Self {
        Self {
            value: XlValue12 { integer },
            xltype: XL_INT,
        }
    }
    pub fn error(code: i32) -> Self {
        Self {
            value: XlValue12 { integer: code },
            xltype: XL_ERR,
        }
    }
    pub fn boolean(value: bool) -> Self {
        Self {
            value: XlValue12 {
                integer: i32::from(value),
            },
            xltype: XL_BOOL,
        }
    }
}

/// The 32 bytes of a native operand exactly as the add-in left them, taken before any
/// conversion follows its pointers (answer 13, step 0: snapshot before conversion). Reads the
/// bytes, never a Rust value, so add-in padding is kept as it was.
/// # Safety
/// `oper` must be nonnull and valid for reading 32 bytes.
pub unsafe fn snapshot_operand(oper: *const XlOper12) -> [u8; 32] {
    unsafe { oper.cast::<[u8; 32]>().read_unaligned() }
}

/// The snapshot as text for a refusal: the type word (base kind and flag bits) and every byte.
pub fn operand_snapshot_text(raw: &[u8; 32]) -> String {
    let xltype = u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]]);
    let bytes = raw.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!("xltype 0x{xltype:04x} (kind 0x{:04x}), bytes {bytes}", xltype & TYPE_MASK)
}

/// Flexible array: `rows * columns` doubles follow the two dimensions.
#[repr(C)]
pub struct Fp12 {
    pub rows: i32,
    pub columns: i32,
    pub values: [f64; 1],
}

pub type Callback12 =
    unsafe extern "system" fn(i32, i32, *const *mut XlOper12, *mut XlOper12) -> i32;

#[cfg(test)]
mod tests {
    use super::*;
    /// Native-only: checks the native C ABI, which is deliberately absent from wasm.
    #[test]
    fn documented_offsets_and_sizes() {
        assert_eq!(std::mem::size_of::<XlOper12>(), 32);
        assert_eq!(std::mem::align_of::<XlOper12>(), 8);
        assert_eq!(std::mem::offset_of!(XlOper12, xltype), 24);
        assert_eq!(std::mem::offset_of!(XlMRef12, rectangles), 4);
        assert_eq!(std::mem::offset_of!(XlSRef12, rectangle), 4);
        assert_eq!(std::mem::size_of::<XlRef12>(), 16);
        assert_eq!(std::mem::offset_of!(Fp12, values), 8);
        assert_eq!(std::mem::offset_of!(Fp12, columns), 4);
        assert_eq!(std::mem::size_of::<XlSRef12>(), 20);
        // XLMREF12 rectangles have a 16-byte stride after the 16-bit count.
        assert_eq!(
            std::mem::size_of::<XlMRef12>() - std::mem::offset_of!(XlMRef12, rectangles),
            16
        );
        // BigData is a composite code that contains the Str bit: no code may test `& XL_STR`
        // to recognise a string; base kinds compare with `xltype & TYPE_MASK == XL_STR`.
        assert_ne!(XL_BIG_DATA & XL_STR, 0);
        assert_ne!(XL_BIG_DATA, XL_STR);
        assert_eq!(XLC_MESSAGE, 32890);
        assert_eq!(
            [ABORT, STACK_OVERFLOW, UNCALCED, NOT_CLUSTER_SAFE],
            [1, 16, 64, 512]
        );
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(std::mem::size_of::<XlReference12>(), 16);
            assert_eq!(std::mem::offset_of!(XlArray12, rows), 8);
            assert_eq!(std::mem::offset_of!(XlArray12, columns), 12);
            assert_eq!(std::mem::offset_of!(XlReference12, sheet), 8);
            assert_eq!(std::mem::offset_of!(XlBigData, byte_count), 8);
            assert_eq!(std::mem::size_of::<XlBigData>(), 16);
            let data = XlBigData {
                data: std::ptr::null_mut(),
                byte_count: 0,
            };
            assert_eq!(std::mem::size_of_val(&data.byte_count), 4);
        }
    }

    /// Native-only: reads the C ABI operand bytes, padding included.
    #[test]
    fn snapshot_keeps_every_byte_and_the_type_word() {
        let mut storage = [0xa5u8; 40];
        storage[4..12].copy_from_slice(&7.5f64.to_le_bytes());
        storage[28..32].copy_from_slice(&(XL_NUM | DLL_FREE).to_le_bytes());
        let raw = unsafe { snapshot_operand(storage.as_ptr().add(4).cast::<XlOper12>()) };
        assert_eq!(&raw[..], &storage[4..36]);
        let text = operand_snapshot_text(&raw);
        assert!(text.starts_with("xltype 0x4001 (kind 0x0001), bytes 0000000000001e40a5a5"), "{text}");
        assert!(text.ends_with("01400000a5a5a5a5"), "{text}");
    }

    /// Native-only: reads the C ABI field beside deliberately nonzero structure padding.
    #[test]
    fn big_data_count_is_a_signed_32_bit_field() {
        for count in [i32::MIN, -1, 0, 1, i32::MAX] {
            let mut bytes = [0xa5u8; std::mem::size_of::<XlBigData>()];
            let offset = std::mem::offset_of!(XlBigData, byte_count);
            bytes[offset..offset + 4].copy_from_slice(&count.to_ne_bytes());
            let field = unsafe {
                std::ptr::read_unaligned(std::ptr::addr_of!(
                    (*bytes.as_ptr().cast::<XlBigData>()).byte_count
                ))
            };
            assert_eq!(field, count);
        }
    }
}
