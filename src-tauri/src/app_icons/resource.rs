//! Read only the icon bytes from the pinned stream. Do not map the executable,
//! resolve its imports, invoke a shell handler or look for adjacent MUI files.
use std::io::{Read, Seek, SeekFrom};

pub(super) const MAX_IMAGE: usize = 300_000;

fn block(file: &mut (impl Read + Seek), offset: u64, size: usize) -> Option<Vec<u8>> {
    if size == 0 || size > MAX_IMAGE {
        return None;
    }
    let mut bytes = vec![0; size];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn dword(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn count(header: &[u8]) -> Option<usize> {
    let n = usize::from(word(header, 4)?);
    (header.starts_with(&[0, 0, 1, 0]) && (1..=64).contains(&n)).then_some(n)
}

// ICO and RT_GROUP_ICON share the same first 12 bytes per entry. Prefer
// a 64-pixel frame for high-DPI displays and then the closest larger frame.
fn frame(entries: &[u8], stride: usize) -> Option<&[u8]> {
    entries
        .chunks_exact(stride)
        .filter(|e| e[0] == e[1] && e[3] == 0)
        .min_by_key(|e| {
            let size = if e[0] == 0 { 256 } else { u16::from(e[0]) };
            (
                size.abs_diff(64),
                size < 64,
                std::cmp::Reverse(u16::from_le_bytes([e[6], e[7]])),
            )
        })
}

pub(super) fn ico(file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    let n = count(&block(file, 0, 6)?)?;
    let entries = block(file, 6, n * 16)?;
    let row = frame(&entries, 16)?;
    let offset = dword(row, 12)?;
    if (offset as usize) < 6 + n * 16 {
        return None;
    }
    block(file, offset.into(), dword(row, 8)? as usize)
}

struct Resources {
    offset: u64,
    rva: u32,
    size: u32,
}

impl Resources {
    // Locate the resource data directory in a single raw PE32/PE32+ section.
    // All subsequent reads must fit in this directory, including icon data.
    fn locate(file: &mut (impl Read + Seek)) -> Option<Self> {
        let dos = block(file, 0, 64)?;
        let nt = u64::from(dword(&dos, 60)?);
        if !dos.starts_with(b"MZ") || !(64..=1_048_576).contains(&nt) {
            return None;
        }
        let header = block(file, nt, 24)?;
        let sections = usize::from(word(&header, 6)?);
        let optional = usize::from(word(&header, 20)?);
        if !header.starts_with(b"PE\0\0") || !(1..=96).contains(&sections) || optional > 1024 {
            return None;
        }
        let data = block(file, nt + 24, optional + 40 * sections)?;
        let (opt, table) = data.split_at(optional);
        let directories = match word(opt, 0)? {
            0x10b => 96,
            0x20b => 112,
            _ => return None,
        };
        if dword(opt, directories - 4)? < 3 {
            return None;
        }
        let rva = dword(opt, directories + 16)?;
        let size = dword(opt, directories + 20)?;
        let end = rva.checked_add(size)?;
        if rva == 0 || size < 16 {
            return None;
        }
        let mut found = None;
        for section in table.as_chunks::<40>().0 {
            let start = dword(section, 12)?;
            let raw = dword(section, 16)?;
            if rva >= start && end <= start.checked_add(raw)? {
                if found.is_some() {
                    return None;
                }
                let offset = u64::from(dword(section, 20)?) + u64::from(rva - start);
                found = Some(Self { offset, rva, size });
            }
        }
        found
    }

    fn read(&self, file: &mut (impl Read + Seek), pos: u32, len: u32) -> Option<Vec<u8>> {
        if pos.checked_add(len)? > self.size {
            return None;
        }
        block(file, self.offset + u64::from(pos), len as usize)
    }

    // Nonnegative selectors are ordinals. Negative selectors denote resource IDs.
    fn entry(
        &self,
        file: &mut (impl Read + Seek),
        pos: u32,
        selector: i32,
        directory: bool,
    ) -> Option<u32> {
        let header = self.read(file, pos, 16)?;
        let n = u32::from(word(&header, 12)?) + u32::from(word(&header, 14)?);
        if !(1..=4096).contains(&n) {
            return None;
        }
        let table = self.read(file, pos.checked_add(16)?, n * 8)?;
        let mut entries = table.as_chunks::<8>().0.iter();
        let row = if selector < 0 {
            entries.find(|e| dword(*e, 0) == Some(selector.unsigned_abs()))?
        } else {
            entries.nth(selector as usize)?
        };
        let value = dword(row, 4)?;
        ((value >> 31 != 0) == directory).then_some(value & 0x7fff_ffff)
    }

    fn resource(&self, file: &mut (impl Read + Seek), kind: i32, selector: i32) -> Option<Vec<u8>> {
        let names = self.entry(file, 0, -kind, true)?;
        let languages = self.entry(file, names, selector, true)?;
        let record = self.entry(file, languages, 0, false)?;
        let data = self.read(file, record, 16)?;
        self.read(
            file,
            dword(&data, 0)?.checked_sub(self.rva)?,
            dword(&data, 4)?,
        )
    }
}

pub(super) fn pe(file: &mut (impl Read + Seek), index: i32) -> Option<Vec<u8>> {
    let resources = Resources::locate(file)?;
    let group = resources.resource(file, 14, index)?;
    let entries = group.get(6..6 + 14 * count(&group)?)?;
    let row = frame(entries, 14)?;
    let id = word(row, 12)?;
    if id == 0 {
        return None;
    }
    let image = resources.resource(file, 3, -i32::from(id))?;
    (image.len() == dword(row, 8)? as usize).then_some(image)
}

// Conventional Windows icon DIBs have bottom-up pixels and a 1-bit AND mask.
// Ignore uncommon encodings instead of delegating parsing to an external codec.
pub(super) fn bitmap(bytes: &[u8]) -> Option<(u32, Vec<u8>)> {
    let width = dword(bytes, 4)?;
    if dword(bytes, 0)? != 40
        || !(1..=256).contains(&width)
        || dword(bytes, 8)? != 2 * width
        || word(bytes, 12)? != 1
        || dword(bytes, 16)? != 0
        || dword(bytes, 32)? != 0
    {
        return None;
    }
    let bpp = match word(bytes, 14)? {
        24 => 3,
        32 => 4,
        _ => return None,
    };
    let n = width as usize;
    let stride = (n * bpp).next_multiple_of(4);
    let mask_stride = n.div_ceil(32) * 4;
    let pixels = bytes.get(40..40 + stride * n)?;
    let alpha = bpp == 4 && pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mask = bytes.get(40 + stride * n..)?;
    if !alpha && mask.len() < mask_stride * n {
        return None;
    }
    let mut rgba = Vec::with_capacity(n * n * 4);
    for y in (0..n).rev() {
        for x in 0..n {
            let p = &pixels[y * stride + x * bpp..];
            let a = if alpha {
                p[3]
            } else if mask[y * mask_stride + x / 8] & (0x80 >> (x % 8)) == 0 {
                255
            } else {
                0
            };
            rgba.extend_from_slice(&[p[2], p[1], p[0], a]);
        }
    }
    Some((width, rgba))
}
