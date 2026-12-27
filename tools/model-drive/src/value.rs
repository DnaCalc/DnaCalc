//! What a cell holds, and how it is written down: the text of tools/workbook-cases' readings (`n:` and sixteen hex
//! digits of the number's bits), so that no answer is ever rounded on its way.

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Number(f64),
    Text(String),
    Logical(bool),
    /// Excel's number of the error: 2007 is #DIV/0!.
    Error(i32),
}

impl Cell {
    pub fn written(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Number(number) => format!("n:{:016x}", number.to_bits()),
            Cell::Text(text) => format!("s:{}", text.escape_default()),
            Cell::Logical(yes) => format!("b:{}", u8::from(*yes)),
            Cell::Error(number) => format!("e:{number}"),
        }
    }
}

/// The digest of a run of answers (FNV-1a, 64 bits): enough to find the first repetition in which two runs differ.
#[derive(Clone, Copy)]
pub struct Digest(pub u64);

impl Default for Digest {
    fn default() -> Self {
        Digest(0xcbf2_9ce4_8422_2325)
    }
}

impl Digest {
    pub fn add(&mut self, cell: &Cell) {
        for byte in cell.written().bytes().chain([b'\n']) {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
}
