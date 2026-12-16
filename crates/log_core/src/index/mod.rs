//! Reading files through a Line Index (openspec change `line-offset-index`):
//! the app keeps where each line is and a few bytes of metadata per line,
//! and reads a line's text again from its `ByteSource` when it is shown.

pub mod arrival;
pub mod cache;
pub mod encoding;
pub mod fast;
pub mod file;
pub mod handles;
pub mod indexing;
pub mod line_index;
pub mod meta;
pub mod scan;
pub mod source;
pub mod tail;
pub mod view_rows;

pub use handles::HandleBudget;
pub(crate) use line_index::LineIndex;
pub(crate) use meta::{MetaTable, RawMeta};
pub(crate) use indexing::Indexed;
pub use source::{BytesSource, ChainSource, DiskSource, ByteSource};

use crate::log_format::CompiledFormat;
use crate::model::LogEntry;
use crate::parser::text::{LineParser, parse_line_with};
use std::borrow::Cow;
use std::io;
use std::ops::Range;

/// Bytes read from a source at a time while indexing it.
const READ_BLOCK: usize = 4 << 20;

/// A file's Line Index and the metadata of its lines.
#[derive(Debug, Clone, Default)]
pub struct FileIndex {
    pub lines: LineIndex,
    pub meta: MetaTable,
}

impl FileIndex {
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Add the next line, its bytes with its line break.
    fn push_line(&mut self, bytes: &[u8], format: Option<&CompiledFormat>) {
        let text = line_index::line_text(bytes);
        self.lines.push(bytes.len() as u64);
        self.meta.push(raw_meta(text, format));
    }

    fn shrink_to_fit(&mut self) {
        self.lines.shrink_to_fit();
        self.meta.shrink_to_fit();
    }

    pub fn heap_bytes(&self) -> usize {
        self.lines.heap_bytes() + self.meta.heap_bytes()
    }
}

/// What a line's text says of itself, read as the app's parser reads it.
fn raw_meta(text: &[u8], format: Option<&CompiledFormat>) -> RawMeta {
    let line = String::from_utf8_lossy(text);
    let event = parse_line_with(0, &line, format);
    let entry = LogEntry::from_event(event);
    RawMeta { not_utf8: matches!(line, Cow::Owned(_)), ..RawMeta::of_entry(&entry) }
}

/// Index every line of `source`, in order, on this thread. The background
/// pipeline (Indexing) gives the same index faster; this is what it is
/// checked against.
pub fn index_source(source: &dyn ByteSource, format: Option<&CompiledFormat>) -> io::Result<FileIndex> {
    let mut index = FileIndex::default();
    let mut carry: Vec<u8> = Vec::new();
    let mut offset = 0u64;
    // As Indexing reads it: a UTF-16 file has no lines, and the first line
    // starts after a UTF-8 byte order mark.
    let head = source.read_range(0, 3)?;
    if encoding::is_utf16(&head) {
        source.release();
        return Ok(index);
    }
    let bom = encoding::utf8_bom_len(&head) as u64;
    if bom > 0 {
        index.lines.skip_start(bom);
        offset = bom;
    }
    loop {
        let mut buf = std::mem::take(&mut carry);
        let have = buf.len();
        buf.resize(have + READ_BLOCK, 0);
        let got = source.read_at(offset, &mut buf[have..])?;
        offset += got as u64;
        buf.truncate(have + got);
        let eof = got < READ_BLOCK;
        let whole = if eof {
            buf.len()
        } else {
            memchr::memrchr(b'\n', &buf).map_or(0, |at| at + 1)
        };
        carry = buf.split_off(whole);
        for line in line_index::split_lines(&buf) {
            index.push_line(line, format);
        }
        if eof {
            break;
        }
    }
    source.release();
    index.shrink_to_fit();
    Ok(index)
}

/// The text of lines `lines` (0-based), read from `source` in one read,
/// without their line breaks. Fails when the source no longer has all of
/// them (the file shrank).
pub fn read_lines(source: &dyn ByteSource, index: &LineIndex, lines: Range<usize>) -> io::Result<Vec<String>> {
    let Some(bytes) = index.byte_range(lines.start, lines.end.min(index.len())) else {
        return Ok(Vec::new());
    };
    let want = usize::try_from(bytes.end - bytes.start).map_err(io::Error::other)?;
    let data = source.read_range(bytes.start, want)?;
    if data.len() < want {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file no longer has these lines"));
    }
    let mut at = 0;
    Ok(index
        .lens(lines.start, lines.end)
        .into_iter()
        .map(|len| {
            let line = &data[at..at + len as usize];
            at += len as usize;
            String::from_utf8_lossy(line_index::line_text(line)).into_owned()
        })
        .collect())
}

/// Lines `lines` (0-based) parsed again into entries with `parser`, as
/// they were read when the whole file was parsed: the same line numbers,
/// and a Continuation Line at the top keeps its Parent Line above.
pub fn read_entries(
    source: &dyn ByteSource,
    index: &FileIndex,
    lines: Range<usize>,
    parser: &mut LineParser,
) -> io::Result<Vec<LogEntry>> {
    let Some(block) = Block::of(index, lines) else { return Ok(Vec::new()) };
    block.read(source, parser)
}

/// What reading a run of lines needs from a file's index, taken under its
/// lock so the bytes are read and parsed with no lock held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Block {
    /// The first line, 0-based.
    pub(crate) first: usize,
    /// Where the first line starts in the file.
    pub(crate) offset: u64,
    /// The length of each line, its line break included.
    pub(crate) lens: Vec<u64>,
    /// The Parent Line (1-based) of a Continuation Line at the top.
    parent: Option<usize>,
}

impl Block {
    /// Lines `lines` of `index`, their lengths decoded in one pass.
    pub(crate) fn of(index: &FileIndex, lines: Range<usize>) -> Option<Self> {
        let (offset, lens) = index.lines.spans(lines.start, lines.end)?;
        let parent = index.meta.get(lines.start).and_then(|m| m.parent_of(lines.start)).map(|p| p + 1);
        Some(Self { first: lines.start, offset, lens, parent })
    }

    /// Past the last line.
    pub(crate) fn end(&self) -> usize {
        self.first + self.lens.len()
    }

    /// Read the lines from `source` in one read and parse them with
    /// `parser`, as they were read when the whole file was parsed. Fails
    /// when the source no longer has all of them (the file shrank).
    pub(crate) fn read(&self, source: &dyn ByteSource, parser: &mut LineParser) -> io::Result<Vec<LogEntry>> {
        let want = usize::try_from(self.lens.iter().sum::<u64>()).map_err(io::Error::other)?;
        let data = source.read_range(self.offset, want)?;
        if data.len() < want {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file no longer has these lines"));
        }
        parser.set_parent(self.parent);
        let mut at = 0;
        Ok(self
            .lens
            .iter()
            .enumerate()
            .map(|(i, &len)| {
                let line = &data[at..at + len as usize];
                at += len as usize;
                let text = String::from_utf8_lossy(line_index::line_text(line));
                parser.parse(self.first + i + 1, &text)
            })
            .collect())
    }
}
