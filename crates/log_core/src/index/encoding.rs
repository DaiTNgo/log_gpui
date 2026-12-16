//! What the first bytes of a local file say about how it is encoded (openspec
//! change `this-computer`, decision 8). Text is read as UTF-8 only: a file
//! that starts with a UTF-16 byte order mark is not indexed (its lines would
//! be rubbish), and a UTF-8 byte order mark is not part of the first line.

/// The UTF-8 byte order mark.
pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// What the UI says of a file that starts with a UTF-16 byte order mark.
pub const UTF16_NOTICE: &str = "This file is UTF-16";

/// How to write it again as UTF-8.
pub const UTF16_REWRITE: &str = "Rewrite it as UTF-8 to read it here. In PowerShell: Get-Content <file> | Set-Content -Encoding utf8 <new file>; elsewhere: iconv -f UTF-16 -t UTF-8 <file> > <new file>";

/// [`UTF16_NOTICE`] with how to write the file again as UTF-8.
pub fn utf16_message() -> String {
    format!("{UTF16_NOTICE}. {UTF16_REWRITE}")
}

/// Whether `head` (the first bytes of a file) starts with a UTF-16 byte
/// order mark: `FF FE` (little endian) or `FE FF` (big endian).
pub fn is_utf16(head: &[u8]) -> bool {
    matches!(head, [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..])
}

/// How many bytes of `head` (the first bytes of a file) are a UTF-8 byte
/// order mark: 3, or 0.
pub fn utf8_bom_len(head: &[u8]) -> usize {
    if head.starts_with(&UTF8_BOM) { UTF8_BOM.len() } else { 0 }
}

/// Whether `head` is the start of a UTF-8 byte order mark that is not all
/// there yet (the writer has not written the rest).
pub fn is_partial_utf8_bom(head: &[u8]) -> bool {
    head.len() < UTF8_BOM.len() && UTF8_BOM.starts_with(head)
}

/// Whether the first bytes of a live file say nothing yet of its encoding:
/// too few to tell a byte order mark from text (none, a part of the UTF-8
/// one, or the first byte of a UTF-16 one).
pub fn is_undecided(head: &[u8]) -> bool {
    is_partial_utf8_bom(head) || matches!(head, [0xFF] | [0xFE])
}
