//! A `NumPy` archive (`.npz`): a zip of `.npy` arrays, read by name with the wanted dimensions. Nothing in it is believed: sizes have limits,
//! and every fault is an error that names the array.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use npyz::{DType, Deserialize, NpyFile, NpyHeader, Order, TypeChar};
use zip::ZipArchive;

use super::ConvertError;

/// The longest text before an array's numbers (`NumPy`'s own `max_header_size`).
const MAX_HEADER: usize = 10_000; // tunables: const (format)
/// The largest array read, unpacked; the largest of a full body has 171 MB.
const MAX_ARRAY: u64 = 1 << 30; // tunables: const (a guard against a broken file, above any known model)
const MAX_NESTING: usize = 8; // tunables: const (a guard against a broken file: brackets within brackets)

/// An array in row order (the last dimension fastest), whichever way the file has it.
pub(super) struct Table<T> {
    pub shape: Vec<usize>,
    pub values: Vec<T>,
}

impl<T> Table<T> {
    /// The entries of one index of the first dimension.
    pub fn row(&self, i: usize) -> &[T] {
        let width = self.shape[1..].iter().product::<usize>();
        &self.values[i * width..(i + 1) * width]
    }
}

pub(super) struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    read: BTreeSet<String>,
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, ConvertError> {
        let hint = if bytes.starts_with(b"<") {
            ": it is a web page, not the model"
        } else if bytes.starts_with(b"version https://git-lfs") {
            ": it is the note that stands for the model in git, not the model"
        } else {
            ""
        };
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| ConvertError::Archive(format!("{e}{hint}")))?;
        Ok(Self { zip, read: BTreeSet::new() })
    }

    pub fn has(&self, array: &str) -> bool {
        self.zip.index_for_name(&format!("{array}.npy")).is_some()
    }

    fn names(&self) -> Vec<String> {
        self.zip.file_names().map(|n| n.map_or_else(|e| format!("(a name that cannot be read: {e})"), |n| n.trim_end_matches(".npy").to_owned())).collect()
    }

    /// `wanted`: the dimensions, `None` for any size.
    pub fn floats(&mut self, array: &str, wanted: &[Option<usize>]) -> Result<Table<f32>, ConvertError> {
        #[expect(clippy::cast_possible_truncation, reason = "the model's own reader makes 32-bit numbers of all of them")]
        let table = self.table(array, wanted, "numbers with a fraction (f4, f8)", |kind, size, npy| match (kind, size) {
            (TypeChar::Float, 4) => Some(npy.into_vec::<f32>()),
            (TypeChar::Float, 8) => Some(npy.into_vec::<f64>().map(|v| v.into_iter().map(|x| x as f32).collect())),
            _ => None,
        })?;
        match table.values.iter().position(|v| !v.is_finite()) {
            Some(at) => Err(fault(array, format!("entry {at} is no number"))),
            None => Ok(table),
        }
    }

    pub fn ints(&mut self, array: &str, wanted: &[Option<usize>]) -> Result<Table<i64>, ConvertError> {
        fn wide<T: Deserialize + Into<i64>>(npy: NpyFile<&[u8]>) -> std::io::Result<Vec<i64>> {
            npy.into_vec::<T>().map(|v| v.into_iter().map(Into::into).collect())
        }
        self.table(array, wanted, "whole numbers (i1 to i8, u1 to u4)", |kind, size, npy| match (kind, size) {
            (TypeChar::Int, 1) => Some(wide::<i8>(npy)),
            (TypeChar::Int, 2) => Some(wide::<i16>(npy)),
            (TypeChar::Int, 4) => Some(wide::<i32>(npy)),
            (TypeChar::Int, 8) => Some(wide::<i64>(npy)),
            (TypeChar::Uint, 1) => Some(wide::<u8>(npy)),
            (TypeChar::Uint, 2) => Some(wide::<u16>(npy)),
            (TypeChar::Uint, 4) => Some(wide::<u32>(npy)),
            _ => None,
        })
    }

    pub fn texts(&mut self, array: &str, wanted: &[Option<usize>]) -> Result<Vec<String>, ConvertError> {
        let table = self.table(array, wanted, "text (U, S)", |kind, _, npy| match kind {
            TypeChar::UnicodeStr | TypeChar::ByteStr => Some(npy.into_vec::<String>()),
            _ => None,
        })?;
        Ok(table.values)
    }

    fn table<T: Clone>(
        &mut self,
        array: &str,
        wanted: &[Option<usize>],
        kinds: &str,
        pick: impl FnOnce(TypeChar, u64, NpyFile<&[u8]>) -> Option<std::io::Result<Vec<T>>>,
    ) -> Result<Table<T>, ConvertError> {
        let wrong = |why: String| fault(array, why);
        if !self.has(array) {
            return Err(ConvertError::Missing { array: array.to_owned(), held: self.names().join(", ") });
        }
        self.read.insert(array.to_owned());
        let mut entry = self.zip.by_name(&format!("{array}.npy")).map_err(|e| wrong(e.to_string()))?;
        let header = header(&mut entry).map_err(&wrong)?;
        let shape: Vec<usize> = header.shape().iter().map(|&n| usize::try_from(n)).collect::<Result<_, _>>().map_err(|e| wrong(e.to_string()))?;
        if shape.len() != wanted.len() || shape.iter().zip(wanted).any(|(n, w)| w.is_some_and(|w| w != *n)) {
            let wanted: Vec<String> = wanted.iter().map(|w| w.map_or_else(|| "any".to_owned(), |w| w.to_string())).collect();
            return Err(ConvertError::Shape { array: array.to_owned(), found: dimensions(&shape), wanted: dimensions(&wanted) });
        }
        let DType::Plain(kind) = header.dtype() else { return Err(wrong(format!("it holds {}, {kinds} expected", header.dtype().descr()))) };
        let bytes = kind.num_bytes().and_then(|b| header.len().checked_mul(b as u64)).filter(|b| *b <= MAX_ARRAY);
        let Some(bytes) = bytes else { return Err(wrong(format!("{} of {kind} is more than this tool reads, or packed as Python objects", dimensions(&shape)))) };
        let mut data = Vec::new();
        // To the end and one byte beyond: at the end the zip's own check sum is compared.
        entry.take(bytes + 1).read_to_end(&mut data).map_err(|e| wrong(e.to_string()))?;
        if data.len() as u64 != bytes {
            return Err(wrong(format!("it holds {} bytes or more, {bytes} expected for {} of {kind}", data.len(), dimensions(&shape))));
        }
        let (order, strides) = (header.order(), header.strides().to_vec());
        let values = pick(kind.type_char(), kind.size_field(), NpyFile::with_header(header, &data[..]));
        let values = values.ok_or_else(|| wrong(format!("it holds {kind}, {kinds} expected")))?.map_err(|e| wrong(e.to_string()))?;
        let values = if order == Order::Fortran && shape.len() > 1 { by_rows(&shape, &strides, &values) } else { values };
        Ok(Table { shape, values })
    }

    /// What nobody asked for, with its dimensions.
    pub fn unread(&mut self) -> Vec<String> {
        let names: Vec<String> = self.names().into_iter().filter(|n| !self.read.contains(n)).collect();
        names
            .into_iter()
            .map(|n| match self.zip.by_name(&format!("{n}.npy")).map_err(|e| e.to_string()).and_then(|mut e| header(&mut e)) {
                Ok(h) => format!("{n} ({} of {})", dimensions(h.shape()), h.dtype().descr()),
                Err(e) => format!("{n} (cannot be read: {e})"),
            })
            .collect()
    }
}

fn fault(array: &str, why: String) -> ConvertError {
    ConvertError::Array { array: array.to_owned(), why }
}

fn dimensions<T: ToString>(shape: &[T]) -> String {
    if shape.is_empty() { "a single value".to_owned() } else { shape.iter().map(T::to_string).collect::<Vec<_>>().join(" x ") }
}

fn by_rows<T: Clone>(shape: &[usize], strides: &[u64], stored: &[T]) -> Vec<T> {
    let mut at = vec![0_usize; shape.len()];
    let mut out = Vec::with_capacity(stored.len());
    for _ in 0..stored.len() {
        #[expect(clippy::cast_possible_truncation, reason = "a stride is no larger than the array in memory")]
        out.push(stored[at.iter().zip(strides).map(|(i, s)| i * *s as usize).sum::<usize>()].clone());
        for d in (0..shape.len()).rev() {
            at[d] += 1;
            if at[d] < shape[d] {
                break;
            }
            at[d] = 0;
        }
    }
    out
}

/// The text before the numbers. Looked over before `npyz` parses it, which multiplies the dimensions and descends into brackets unguarded.
fn header(entry: &mut impl Read) -> Result<NpyHeader, String> {
    let mut read = |n: usize| {
        let mut out = vec![0; n];
        entry.read_exact(&mut out).map(|()| out).map_err(|e| format!("it is cut off: {e}"))
    };
    let mut start = read(8)?;
    if !start.starts_with(b"\x93NUMPY") {
        return Err("it is no NumPy array".to_owned());
    }
    let size = read(if start[6] == 1 { 2 } else { 4 })?;
    let length = size.iter().rev().fold(0_usize, |sum, b| (sum << 8) | usize::from(*b));
    if length > MAX_HEADER {
        return Err(format!("its header of {length} bytes is longer than NumPy's own limit"));
    }
    let text = read(length)?;
    let mut depth = 0_usize;
    for b in &text {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > MAX_NESTING {
            return Err("its header is broken".to_owned());
        }
    }
    let words = String::from_utf8_lossy(&text);
    let after = words.find("shape").map_or("", |i| &words[i..]);
    let numbers = after.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty());
    let items = numbers.map(|n| n.parse::<u64>().ok()).try_fold(1_u64, |all, n| all.checked_mul(n?.max(1)));
    if items.is_none_or(|n| n > MAX_ARRAY) {
        return Err("it claims more entries than this tool reads".to_owned());
    }
    start.extend(size);
    start.extend(text);
    NpyHeader::from_reader(&start[..]).map_err(|e| e.to_string())
}
