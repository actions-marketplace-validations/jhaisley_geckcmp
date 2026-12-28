//! Minimal 32-bit PE reader: map virtual addresses to file bytes.

use anyhow::{bail, Context, Result};

pub struct Section {
    pub name: String,
    pub va: u32,
    pub vsize: u32,
    pub raw: u32,
    pub raw_size: u32,
}

pub struct Pe {
    pub bytes: Vec<u8>,
    pub image_base: u32,
    pub sections: Vec<Section>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(at..at + 2).context("truncated PE")?.try_into()?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(at..at + 4).context("truncated PE")?.try_into()?,
    ))
}

impl Pe {
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        if bytes.get(..2) != Some(b"MZ") {
            bail!("not an executable (no MZ header)");
        }
        let pe = u32_at(&bytes, 0x3C)? as usize;
        if bytes.get(pe..pe + 4) != Some(b"PE\0\0") {
            bail!("no PE header");
        }
        let nsec = u16_at(&bytes, pe + 6)? as usize;
        let opt_size = u16_at(&bytes, pe + 20)? as usize;
        let opt = pe + 24;
        if u16_at(&bytes, opt)? != 0x10B {
            bail!("not a 32-bit executable");
        }
        let image_base = u32_at(&bytes, opt + 28)?;
        let mut sections = Vec::new();
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            let name = String::from_utf8_lossy(bytes.get(s..s + 8).context("truncated PE")?)
                .trim_end_matches('\0')
                .to_string();
            sections.push(Section {
                name,
                vsize: u32_at(&bytes, s + 8)?,
                va: u32_at(&bytes, s + 12)?,
                raw_size: u32_at(&bytes, s + 16)?,
                raw: u32_at(&bytes, s + 20)?,
            });
        }
        Ok(Self {
            bytes,
            image_base,
            sections,
        })
    }

    /// File offset of a virtual address, if it lies in a section's raw data.
    pub fn offset(&self, va: u32) -> Option<usize> {
        let rva = va.checked_sub(self.image_base)?;
        self.sections.iter().find_map(|s| {
            (rva >= s.va && rva < s.va + s.raw_size.min(s.vsize.max(s.raw_size)))
                .then(|| (s.raw + (rva - s.va)) as usize)
        })
    }

    pub fn u32_va(&self, va: u32) -> Option<u32> {
        let o = self.offset(va)?;
        Some(u32::from_le_bytes(
            self.bytes.get(o..o + 4)?.try_into().ok()?,
        ))
    }

    /// A NUL-terminated printable ASCII string at `va` (None if absent or not text).
    pub fn cstr(&self, va: u32) -> Option<String> {
        if va == 0 {
            return None;
        }
        let o = self.offset(va)?;
        let tail = self.bytes.get(o..)?;
        let end = tail.iter().take(512).position(|&b| b == 0)?;
        let s = &tail[..end];
        s.iter()
            .all(|&b| (0x20..0x7F).contains(&b) || b == b'\t' || b == b'\n' || b == b'\r')
            .then(|| String::from_utf8_lossy(s).into_owned())
    }

    /// Virtual address of a file offset.
    pub fn va_of(&self, offset: usize) -> Option<u32> {
        let off = u32::try_from(offset).ok()?;
        self.sections.iter().find_map(|s| {
            (off >= s.raw && off < s.raw + s.raw_size)
                .then(|| self.image_base + s.va + (off - s.raw))
        })
    }
}
