use calcforms_formfile::FormFile;

fn main() {
    let mut form = FormFile::blank().unwrap();
    form.header.code = "Public Sub ShowSize()\r\n    MsgBox \"Ø±0.1 mm\"\r\nEnd Sub\r\n".into();
    form.header.set("Caption", "\"Café\"").unwrap();
    let (frm, frx) = form.encode().unwrap();
    let mut opened = FormFile::open(&frm, &frx, false).unwrap();
    assert_eq!(opened.header.code, form.header.code);
    println!(
        "Before  {}",
        opened.header.code.lines().nth(1).unwrap().trim()
    );

    opened.header.set("Caption", "\"Cafe\"").unwrap();
    let (new_frm, new_frx) = opened.encode().unwrap();
    assert_eq!(frx, new_frx);
    assert_eq!(frm.len(), new_frm.len());
    assert_eq!(frm.iter().zip(&new_frm).filter(|(a, b)| a != b).count(), 1);
    let reopened = FormFile::open(&new_frm, &new_frx, false).unwrap();
    println!(
        "After   {}",
        reopened.header.code.lines().nth(1).unwrap().trim()
    );
}
