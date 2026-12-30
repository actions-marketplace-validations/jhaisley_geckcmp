//! Fallout: New Vegas plugin (ESP/ESM) reading and writing.
//!
//! A plugin is a TES4 header record followed by top-level groups. Records keep their original
//! bytes until something changes them, so writing an unchanged plugin reproduces it exactly.

use anyhow::{bail, Context, Result};
use std::io::{Read, Write};
use std::path::Path;

pub mod create;
pub mod loadorder;

/// Record flag: the record body is zlib-compressed (u32 decompressed size, then the stream).
pub const FLAG_COMPRESSED: u32 = 0x0004_0000;

/// A four-character code such as `SCPT` or `EDID`.
pub type Sig = [u8; 4];

pub fn sig_str(s: &Sig) -> String {
    String::from_utf8_lossy(s).into_owned()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subrecord {
    pub sig: Sig,
    pub data: Vec<u8>,
}

impl Subrecord {
    pub fn new(sig: &Sig, data: Vec<u8>) -> Self {
        Self { sig: *sig, data }
    }

    /// The data as a NUL-terminated string (EDID, SCVR, SCTX...).
    pub fn zstring(&self) -> String {
        let end = self
            .data
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.data.len());
        // FNV text is Windows-1252; Latin-1 is close enough for identifiers
        self.data[..end].iter().map(|&b| b as char).collect()
    }
}

#[derive(Clone, Debug)]
pub struct Record {
    pub sig: Sig,
    pub flags: u32,
    pub form_id: u32,
    /// Version-control info, form version and the unknown u16 (bytes 16..24 of the header).
    pub tail: [u8; 8],
    /// The body exactly as stored (compressed when FLAG_COMPRESSED is set).
    body: Vec<u8>,
}

impl Record {
    pub fn is_compressed(&self) -> bool {
        self.flags & FLAG_COMPRESSED != 0
    }

    /// The stored body bytes, compressed or not.
    pub fn raw_body(&self) -> &[u8] {
        &self.body
    }

    /// The uncompressed subrecord data.
    pub fn data(&self) -> Result<Vec<u8>> {
        if !self.is_compressed() {
            return Ok(self.body.clone());
        }
        if self.body.len() < 4 {
            bail!("compressed record {:08X} too short", self.form_id);
        }
        let size = u32::from_le_bytes(self.body[..4].try_into().unwrap()) as usize;
        let mut out = Vec::with_capacity(size);
        if flate2::read::ZlibDecoder::new(&self.body[4..])
            .read_to_end(&mut out)
            .is_ok()
        {
            return Ok(out);
        }
        // a few vanilla records carry a bad zlib checksum: inflate the raw stream instead,
        // skipping the 2-byte zlib header and ignoring the trailer
        out.clear();
        flate2::read::DeflateDecoder::new(self.body.get(6..).unwrap_or_default())
            .read_to_end(&mut out)
            .with_context(|| format!("decompressing record {:08X}", self.form_id))?;
        if out.len() != size {
            bail!(
                "record {:08X} inflated to {} bytes, header says {size}",
                self.form_id,
                out.len()
            );
        }
        Ok(out)
    }

    pub fn subrecords(&self) -> Result<Vec<Subrecord>> {
        parse_subrecords(&self.data()?)
    }

    /// Replace the record's subrecords. A compressed record is recompressed.
    pub fn set_subrecords(&mut self, subs: &[Subrecord]) -> Result<()> {
        let data = write_subrecords(subs)?;
        self.body = if self.is_compressed() {
            let mut enc =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(&data)?;
            let mut body = (data.len() as u32).to_le_bytes().to_vec();
            body.extend(enc.finish()?);
            body
        } else {
            data
        };
        Ok(())
    }

    /// The EditorID, if the record has one.
    pub fn editor_id(&self) -> Result<Option<String>> {
        Ok(self
            .subrecords()?
            .into_iter()
            .find(|s| &s.sig == b"EDID")
            .map(|s| s.zstring()))
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub label: [u8; 4],
    pub group_type: i32,
    /// Stamp and unknown fields (bytes 16..24 of the group header).
    pub tail: [u8; 8],
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Record(Record),
    Group(Group),
}

#[derive(Clone, Debug)]
pub struct Plugin {
    pub header: Record,
    pub groups: Vec<Item>,
}

impl Plugin {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut pos = 0;
        let header = match read_item(bytes, &mut pos)? {
            Item::Record(r) if &r.sig == b"TES4" => r,
            _ => bail!("plugin does not start with a TES4 record"),
        };
        let mut groups = Vec::new();
        while pos < bytes.len() {
            groups.push(read_item(bytes, &mut pos)?);
        }
        Ok(Self { header, groups })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        write_record(&mut out, &self.header)?;
        for item in &self.groups {
            write_item(&mut out, item)?;
        }
        Ok(out)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let tmp = path.with_extension("geckcmp.tmp");
        std::fs::write(&tmp, self.to_bytes()?)?;
        std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
        Ok(())
    }

    /// Master file names from the TES4 header, in order.
    pub fn masters(&self) -> Result<Vec<String>> {
        Ok(self
            .header
            .subrecords()?
            .into_iter()
            .filter(|s| &s.sig == b"MAST")
            .map(|s| s.zstring())
            .collect())
    }

    /// Visit every record (depth first, in file order).
    pub fn for_each_record<'a>(&'a self, f: &mut dyn FnMut(&'a Record)) {
        fn walk<'a>(items: &'a [Item], f: &mut dyn FnMut(&'a Record)) {
            for item in items {
                match item {
                    Item::Record(r) => f(r),
                    Item::Group(g) => walk(&g.items, f),
                }
            }
        }
        walk(&self.groups, f);
    }

    /// Visit every record mutably.
    pub fn for_each_record_mut(
        &mut self,
        f: &mut dyn FnMut(&mut Record) -> Result<()>,
    ) -> Result<()> {
        fn walk(items: &mut [Item], f: &mut dyn FnMut(&mut Record) -> Result<()>) -> Result<()> {
            for item in items {
                match item {
                    Item::Record(r) => f(r)?,
                    Item::Group(g) => walk(&mut g.items, f)?,
                }
            }
            Ok(())
        }
        walk(&mut self.groups, f)
    }
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .with_context(|| format!("truncated at offset {at}"))
}

fn read_item(b: &[u8], pos: &mut usize) -> Result<Item> {
    let start = *pos;
    if b.len() < start + 24 {
        bail!("truncated header at offset {start}");
    }
    let sig: Sig = b[start..start + 4].try_into().unwrap();
    let size = u32_at(b, start + 4)? as usize;
    if &sig == b"GRUP" {
        let end = start + size;
        if size < 24 || end > b.len() {
            bail!("bad group size {size} at offset {start}");
        }
        let label = b[start + 8..start + 12].try_into().unwrap();
        let group_type = u32_at(b, start + 12)? as i32;
        let tail = b[start + 16..start + 24].try_into().unwrap();
        *pos = start + 24;
        let mut items = Vec::new();
        while *pos < end {
            items.push(read_item(b, pos)?);
        }
        if *pos != end {
            bail!("group at offset {start} overruns its size");
        }
        Ok(Item::Group(Group {
            label,
            group_type,
            tail,
            items,
        }))
    } else {
        let end = start + 24 + size;
        if end > b.len() {
            bail!("record at offset {start} overruns the file");
        }
        *pos = end;
        Ok(Item::Record(Record {
            sig,
            flags: u32_at(b, start + 8)?,
            form_id: u32_at(b, start + 12)?,
            tail: b[start + 16..start + 24].try_into().unwrap(),
            body: b[start + 24..end].to_vec(),
        }))
    }
}

fn write_record(out: &mut Vec<u8>, r: &Record) -> Result<()> {
    out.extend_from_slice(&r.sig);
    out.extend_from_slice(&u32::try_from(r.body.len())?.to_le_bytes());
    out.extend_from_slice(&r.flags.to_le_bytes());
    out.extend_from_slice(&r.form_id.to_le_bytes());
    out.extend_from_slice(&r.tail);
    out.extend_from_slice(&r.body);
    Ok(())
}

fn write_item(out: &mut Vec<u8>, item: &Item) -> Result<()> {
    match item {
        Item::Record(r) => write_record(out, r),
        Item::Group(g) => {
            let start = out.len();
            out.extend_from_slice(b"GRUP");
            out.extend_from_slice(&[0; 4]); // size, patched below
            out.extend_from_slice(&g.label);
            out.extend_from_slice(&g.group_type.to_le_bytes());
            out.extend_from_slice(&g.tail);
            for child in &g.items {
                write_item(out, child)?;
            }
            let size = u32::try_from(out.len() - start)?;
            out[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
            Ok(())
        }
    }
}

/// Split record data into subrecords. An `XXXX` subrecord gives the 32-bit size of the next one.
pub fn parse_subrecords(data: &[u8]) -> Result<Vec<Subrecord>> {
    let mut subs = Vec::new();
    let mut q = 0;
    let mut big: Option<usize> = None;
    while q < data.len() {
        if data.len() < q + 6 {
            bail!("truncated subrecord header at {q}");
        }
        let sig: Sig = data[q..q + 4].try_into().unwrap();
        let mut len = u16::from_le_bytes([data[q + 4], data[q + 5]]) as usize;
        if let Some(n) = big.take() {
            len = n;
        }
        let body = data
            .get(q + 6..q + 6 + len)
            .with_context(|| format!("subrecord {} overruns its record", sig_str(&sig)))?;
        if &sig == b"XXXX" {
            big = Some(u32_at(body, 0)? as usize);
        } else {
            subs.push(Subrecord::new(&sig, body.to_vec()));
        }
        q += 6 + len;
    }
    Ok(subs)
}

pub fn write_subrecords(subs: &[Subrecord]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for s in subs {
        if s.data.len() > u16::MAX as usize {
            out.extend_from_slice(b"XXXX");
            out.extend_from_slice(&4u16.to_le_bytes());
            out.extend_from_slice(&u32::try_from(s.data.len())?.to_le_bytes());
            out.extend_from_slice(&s.sig);
            out.extend_from_slice(&0u16.to_le_bytes());
        } else {
            out.extend_from_slice(&s.sig);
            out.extend_from_slice(&(s.data.len() as u16).to_le_bytes());
        }
        out.extend_from_slice(&s.data);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(sig: &Sig, data: &[u8]) -> Vec<u8> {
        let mut v = sig.to_vec();
        v.extend_from_slice(&(data.len() as u16).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    fn record(sig: &Sig, flags: u32, fid: u32, body: &[u8]) -> Vec<u8> {
        let mut v = sig.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_le_bytes());
        v.extend_from_slice(&flags.to_le_bytes());
        v.extend_from_slice(&fid.to_le_bytes());
        v.extend_from_slice(&[1, 2, 3, 4, 15, 0, 0, 0]);
        v.extend_from_slice(body);
        v
    }

    fn group(label: &Sig, children: &[u8]) -> Vec<u8> {
        let mut v = b"GRUP".to_vec();
        v.extend_from_slice(&((24 + children.len()) as u32).to_le_bytes());
        v.extend_from_slice(label);
        v.extend_from_slice(&0i32.to_le_bytes());
        v.extend_from_slice(&[9, 9, 0, 0, 0, 0, 0, 0]);
        v.extend_from_slice(children);
        v
    }

    fn sample() -> Vec<u8> {
        let mut hdr = sub(b"HEDR", &[0; 12]);
        hdr.extend(sub(b"MAST", b"FalloutNV.esm\0"));
        hdr.extend(sub(b"DATA", &[0; 8]));
        let mut out = record(b"TES4", 0, 0, &hdr);
        let mut scpt = sub(b"EDID", b"TestScript\0");
        scpt.extend(sub(b"SCDA", &[0x1d, 0, 0, 0]));
        out.extend(group(b"SCPT", &record(b"SCPT", 0, 0x0100_0800, &scpt)));
        out
    }

    #[test]
    fn round_trip_is_identical() {
        let bytes = sample();
        let p = Plugin::parse(&bytes).unwrap();
        assert_eq!(p.masters().unwrap(), vec!["FalloutNV.esm".to_string()]);
        assert_eq!(p.to_bytes().unwrap(), bytes);
    }

    #[test]
    fn editing_a_record_fixes_group_size() {
        let mut p = Plugin::parse(&sample()).unwrap();
        p.for_each_record_mut(&mut |r| {
            let mut subs = r.subrecords()?;
            subs.push(Subrecord::new(b"SCTX", b"scn TestScript".to_vec()));
            r.set_subrecords(&subs)
        })
        .unwrap();
        let again = Plugin::parse(&p.to_bytes().unwrap()).unwrap();
        let mut seen = Vec::new();
        again.for_each_record(&mut |r| seen.push(r.subrecords().unwrap().len()));
        assert_eq!(seen, vec![3]);
    }

    #[test]
    fn compressed_records_decode_and_reencode() {
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        let data = sub(b"EDID", b"Squeezed\0");
        enc.write_all(&data).unwrap();
        let mut body = (data.len() as u32).to_le_bytes().to_vec();
        body.extend(enc.finish().unwrap());
        let mut bytes = sample();
        bytes.extend(group(
            b"MISC",
            &record(b"MISC", FLAG_COMPRESSED, 0x0100_0801, &body),
        ));
        let mut p = Plugin::parse(&bytes).unwrap();
        assert_eq!(p.to_bytes().unwrap(), bytes);
        p.for_each_record_mut(&mut |r| {
            if r.is_compressed() {
                assert_eq!(r.editor_id()?.as_deref(), Some("Squeezed"));
                let subs = r.subrecords()?;
                r.set_subrecords(&subs)?;
                assert_eq!(r.editor_id()?.as_deref(), Some("Squeezed"));
            }
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn xxxx_subrecords_round_trip() {
        let big = Subrecord::new(b"OFST", vec![7; 70_000]);
        let bytes = write_subrecords(std::slice::from_ref(&big)).unwrap();
        assert_eq!(parse_subrecords(&bytes).unwrap(), vec![big]);
    }
}
