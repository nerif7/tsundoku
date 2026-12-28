//! ISBN: dirapikan (tanpa tanda hubung/spasi) dan diperiksa checksum-nya.
//!
//! Kolom `isbn` juga boleh berisi kode lain (mis. kode produk toko 9 digit), sesuai
//! keputusan user 2026-12-17. Checksum hanya diperiksa untuk kode yang berbentuk ISBN
//! (10 atau 13 digit), supaya salah ketik ISBN tetap ketahuan.

use crate::models::Book;

/// Hapus tanda hubung dan spasi, huruf `x` jadi `X`.
fn strip(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn valid_isbn13(s: &str) -> bool {
    if s.len() != 13 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let sum: u32 = s
        .bytes()
        .enumerate()
        .map(|(i, b)| (b - b'0') as u32 * if i % 2 == 0 { 1 } else { 3 })
        .sum();
    sum.is_multiple_of(10)
}

fn valid_isbn10(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || !b[..9].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let last = match b[9] {
        d @ b'0'..=b'9' => (d - b'0') as u32,
        b'X' => 10,
        _ => return false,
    };
    let sum: u32 = b[..9]
        .iter()
        .enumerate()
        .map(|(i, d)| (d - b'0') as u32 * (10 - i as u32))
        .sum::<u32>()
        + last;
    sum.is_multiple_of(11)
}

/// Berbentuk ISBN-10 (9 digit + digit/X) atau ISBN-13 (13 digit)?
fn looks_like_isbn(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() == 13 && b.iter().all(u8::is_ascii_digit))
        || (b.len() == 10 && b[..9].iter().all(u8::is_ascii_digit) && (b[9].is_ascii_digit() || b[9] == b'X'))
}

/// ISBN asli yang valid (bukan kode lain)?
pub fn is_valid_isbn(s: &str) -> bool {
    valid_isbn13(s) || valid_isbn10(s)
}

/// `Ok(None)` kalau kosong, `Ok(Some(kode rapi))` untuk ISBN valid atau kode lain,
/// `Err(kode rapi)` kalau berbentuk ISBN tapi checksum-nya salah (kemungkinan salah ketik).
pub fn normalize(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else { return Ok(None) };
    let s = strip(raw);
    if s.is_empty() {
        return Ok(None);
    }
    if looks_like_isbn(&s) && !is_valid_isbn(&s) {
        Err(s)
    } else {
        Ok(Some(s))
    }
}

/// Untuk data dari luar (import file, migrasi): rapikan, tapi jangan pernah membuang atau
/// menolak isinya. Kode berbentuk ISBN dengan checksum salah disimpan apa adanya.
pub fn tidy(book: &mut Book) {
    book.isbn = match normalize(book.isbn.as_deref()) {
        Ok(v) => v,
        Err(code) => Some(code),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isbn_valid_dan_dirapikan() {
        // ISBN asli dari koleksi
        assert_eq!(normalize(Some("9786230305528")), Ok(Some("9786230305528".into())));
        assert_eq!(normalize(Some("978-623-030-552-8")), Ok(Some("9786230305528".into())));
        assert_eq!(normalize(Some(" 978 623 030 5528 ")), Ok(Some("9786230305528".into())));
        // ISBN-10 dengan X
        assert_eq!(normalize(Some("0-8044-2957-x")), Ok(Some("080442957X".into())));
        assert_eq!(normalize(Some("")), Ok(None));
        assert_eq!(normalize(Some("  ")), Ok(None));
        assert_eq!(normalize(None), Ok(None));
    }

    #[test]
    fn kode_lain_tetap_diterima() {
        // kode produk Gramedia 9 digit: disimpan apa adanya (keputusan user)
        assert_eq!(normalize(Some("512402026")), Ok(Some("512402026".into())));
        assert!(!is_valid_isbn("512402026"));
        assert_eq!(normalize(Some("abc-123")), Ok(Some("ABC123".into())));
    }

    #[test]
    fn checksum_salah_ditolak_di_form_tapi_disimpan_dari_import() {
        // digit terakhir salah ketik
        assert_eq!(normalize(Some("978-6230305529")), Err("9786230305529".into()));
        let mut b = crate::data::tests::test_book("x", Some("978-6230305529"), "unread", None, None);
        tidy(&mut b);
        assert_eq!(b.isbn.as_deref(), Some("9786230305529"));
    }
}
