//! The bytes of an Index Cache (`persist-line-index`, decision 3): plain
//! little-endian numbers and length-prefixed runs, written and read by hand
//! so a value read back is the value written, bit for bit (a time as its
//! `f64` bits, not as text).

/// What a cache that cannot be read says: it is then not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bad(pub String);

impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Read<T> = Result<T, Bad>;

/// Bytes being written.
#[derive(Default)]
pub struct Writer {
    pub buf: Vec<u8>,
}

impl Writer {
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn usize(&mut self, v: usize) {
        self.u64(v as u64);
    }

    pub fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }

    pub fn opt<T>(&mut self, v: Option<T>, mut put: impl FnMut(&mut Self, T)) {
        match v {
            None => self.u8(0),
            Some(v) => {
                self.u8(1);
                put(self, v);
            }
        }
    }

    pub fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.usize(v.len());
        self.buf.extend_from_slice(v);
    }

    /// A run of items: its length, then each.
    pub fn seq<T>(&mut self, items: impl ExactSizeIterator<Item = T>, mut put: impl FnMut(&mut Self, T)) {
        self.usize(items.len());
        self.buf.reserve(items.len());
        for item in items {
            put(self, item);
        }
    }

    pub(crate) fn u16s(&mut self, v: &[u16]) {
        self.usize(v.len());
        self.buf.reserve(v.len() * 2);
        for x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }

    pub fn u32s(&mut self, v: &[u32]) {
        self.usize(v.len());
        self.buf.reserve(v.len() * 4);
        for x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }

    pub fn u64s(&mut self, v: &[u64]) {
        self.usize(v.len());
        self.buf.reserve(v.len() * 8);
        for x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }

    pub(crate) fn f64s(&mut self, v: &[f64]) {
        self.usize(v.len());
        self.buf.reserve(v.len() * 8);
        for x in v {
            self.buf.extend_from_slice(&x.to_bits().to_le_bytes());
        }
    }
}

/// Bytes being read.
pub struct Reader<'a> {
    buf: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, at: 0 }
    }

    pub fn at_end(&self) -> bool {
        self.at == self.buf.len()
    }

    pub fn take(&mut self, n: usize) -> Read<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or_else(|| Bad("cut short".into()))?;
        let out = &self.buf[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Read<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("N bytes"))
    }

    pub fn u8(&mut self) -> Read<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Read<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            b => Err(Bad(format!("not a bool: {b}"))),
        }
    }

    pub fn u16(&mut self) -> Read<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Read<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Read<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub fn i64(&mut self) -> Read<i64> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    pub fn usize(&mut self) -> Read<usize> {
        usize::try_from(self.u64()?).map_err(|_| Bad("too large".into()))
    }

    pub fn f64(&mut self) -> Read<f64> {
        Ok(f64::from_bits(self.u64()?))
    }

    pub fn opt<T>(&mut self, get: impl FnOnce(&mut Self) -> Read<T>) -> Read<Option<T>> {
        match self.u8()? {
            0 => Ok(None),
            1 => get(self).map(Some),
            b => Err(Bad(format!("not an option: {b}"))),
        }
    }

    pub fn bytes(&mut self) -> Read<&'a [u8]> {
        let n = self.usize()?;
        self.take(n)
    }

    pub fn str(&mut self) -> Read<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| Bad("not UTF-8".into()))
    }

    /// A length that the bytes left can hold, `each` bytes per item.
    fn len_of(&mut self, each: usize) -> Read<usize> {
        let n = self.usize()?;
        if n.checked_mul(each).is_none_or(|b| b > self.buf.len() - self.at) {
            return Err(Bad("cut short".into()));
        }
        Ok(n)
    }

    pub fn seq<T>(&mut self, mut get: impl FnMut(&mut Self) -> Read<T>) -> Read<Vec<T>> {
        let n = self.len_of(1)?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(get(self)?);
        }
        Ok(out)
    }

    pub(crate) fn u16s(&mut self) -> Read<Vec<u16>> {
        let n = self.len_of(2)?;
        Ok(self.take(n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
    }

    pub fn u32s(&mut self) -> Read<Vec<u32>> {
        let n = self.len_of(4)?;
        Ok(self.take(n * 4)?.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect())
    }

    pub fn u64s(&mut self) -> Read<Vec<u64>> {
        let n = self.len_of(8)?;
        Ok(self.take(n * 8)?.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect())
    }

    pub(crate) fn f64s(&mut self) -> Read<Vec<f64>> {
        let n = self.len_of(8)?;
        Ok(self.take(n * 8)?.chunks_exact(8).map(|c| f64::from_bits(u64::from_le_bytes(c.try_into().unwrap()))).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_back_bit_for_bit() {
        let mut w = Writer::default();
        w.u8(7);
        w.bool(true);
        w.u16(65_000);
        w.u32(4_000_000_000);
        w.i64(i64::MIN);
        w.f64(1_788_566_400.123_456_7);
        w.f64(f64::NAN);
        w.opt(Some(3u64), |w, v| w.u64(v));
        w.opt(None::<u64>, |w, v| w.u64(v));
        w.str("héllo");
        w.u16s(&[1, 2, u16::MAX]);
        w.f64s(&[0.1, -0.0]);
        w.seq(["a", "bc"].into_iter(), |w, s| w.str(s));
        let mut r = Reader::new(&w.buf);
        assert_eq!(r.u8(), Ok(7));
        assert_eq!(r.bool(), Ok(true));
        assert_eq!(r.u16(), Ok(65_000));
        assert_eq!(r.u32(), Ok(4_000_000_000));
        assert_eq!(r.i64(), Ok(i64::MIN));
        assert_eq!(r.f64().unwrap().to_bits(), 1_788_566_400.123_456_7f64.to_bits());
        assert!(r.f64().unwrap().is_nan());
        assert_eq!(r.opt(|r| r.u64()), Ok(Some(3)));
        assert_eq!(r.opt(|r| r.u64()), Ok(None));
        assert_eq!(r.str(), Ok("héllo".to_string()));
        assert_eq!(r.u16s(), Ok(vec![1, 2, u16::MAX]));
        let f = r.f64s().unwrap();
        assert_eq!((f[0], f[1].to_bits()), (0.1, (-0.0f64).to_bits()));
        assert_eq!(r.seq(|r| r.str()), Ok(vec!["a".to_string(), "bc".to_string()]));
        assert!(r.at_end());
    }

    #[test]
    fn a_cut_or_lying_buffer_is_bad_not_a_panic() {
        let mut w = Writer::default();
        w.u64s(&[1, 2, 3]);
        let cut = &w.buf[..w.buf.len() - 1];
        assert!(Reader::new(cut).u64s().is_err());
        // A length far beyond the bytes: refused before allocating.
        let mut w = Writer::default();
        w.u64(u64::MAX / 2);
        assert!(Reader::new(&w.buf).u16s().is_err());
        assert!(Reader::new(&w.buf).seq(|r| r.u8()).is_err());
    }
}
