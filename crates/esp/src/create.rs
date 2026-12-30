//! Creating new records: FormID allocation from the TES4 header and top-level group placement.

use crate::{Group, Item, Plugin, Record, Sig, Subrecord};
use anyhow::{bail, Context, Result};

/// The order of top-level groups in a Fallout: New Vegas plugin, as the GECK writes them
/// (read from the group order of FalloutNV.esm). A new group goes before the first existing
/// group that comes later in this list; groups not listed here are skipped over.
pub const TOP_LEVEL_ORDER: &[&Sig] = &[
    b"GMST", b"TXST", b"MICN", b"GLOB", b"CLAS", b"FACT", b"HDPT", b"HAIR", b"EYES", b"RACE",
    b"SOUN", b"ASPC", b"MGEF", b"SCPT", b"LTEX", b"ENCH", b"SPEL", b"ACTI", b"TACT", b"TERM",
    b"ARMO", b"BOOK", b"CONT", b"DOOR", b"INGR", b"LIGH", b"MISC", b"STAT", b"SCOL", b"MSTT",
    b"PWAT", b"GRAS", b"TREE", b"FURN", b"WEAP", b"AMMO", b"NPC_", b"CREA", b"LVLC", b"LVLN",
    b"KEYM", b"ALCH", b"IDLM", b"NOTE", b"COBJ", b"PROJ", b"LVLI", b"WTHR", b"CLMT", b"REGN",
    b"NAVI", b"CELL", b"WRLD", b"DIAL", b"QUST", b"IDLE", b"PACK", b"CSTY", b"LSCR", b"ANIO",
    b"WATR", b"EFSH", b"EXPL", b"DEBR", b"IMGS", b"IMAD", b"FLST", b"PERK", b"BPTD", b"ADDN",
    b"AVIF", b"RADS", b"CAMS", b"CPTH", b"VTYP", b"IPCT", b"IPDS", b"ARMA", b"ECZN", b"MESG",
    b"RGDL", b"DOBJ", b"LGTM", b"MUSC", b"IMOD", b"REPU", b"RCPE", b"RCCT", b"CHIP", b"CSNO",
    b"LSCT", b"MSET", b"ALOC", b"CHAL", b"AMEF", b"CCRD", b"CMNY", b"CDCK", b"DEHY", b"HUNG",
    b"SLPD",
];

/// Lowest FormID the game gives to a plugin's own records (below that is reserved).
const FIRST_OBJECT_ID: u32 = 0x800;

impl Record {
    /// A record built from subrecords.
    pub fn new(
        sig: &Sig,
        flags: u32,
        form_id: u32,
        tail: [u8; 8],
        subs: &[Subrecord],
    ) -> Result<Self> {
        Ok(Self {
            sig: *sig,
            flags,
            form_id,
            tail,
            body: crate::write_subrecords(subs)?,
        })
    }
}

impl Plugin {
    /// The "next object ID" from the TES4 header's HEDR (a u32 at offset 8 of its data).
    pub fn next_object_id(&self) -> Result<u32> {
        let hedr = self
            .header
            .subrecords()?
            .into_iter()
            .find(|s| &s.sig == b"HEDR")
            .context("plugin has no HEDR subrecord")?;
        hedr.data
            .get(8..12)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .context("HEDR is too short")
    }

    /// Update HEDR's next object ID and add `records` to its record count (groups count too).
    fn update_hedr(&mut self, next: Option<u32>, added: u32) -> Result<()> {
        let mut subs = self.header.subrecords()?;
        let hedr = subs
            .iter_mut()
            .find(|s| &s.sig == b"HEDR")
            .context("plugin has no HEDR subrecord")?;
        if hedr.data.len() < 12 {
            bail!("HEDR is too short");
        }
        let count = u32::from_le_bytes(hedr.data[4..8].try_into().unwrap());
        hedr.data[4..8].copy_from_slice(&count.saturating_add(added).to_le_bytes());
        if let Some(n) = next {
            hedr.data[8..12].copy_from_slice(&n.to_le_bytes());
        }
        self.header.set_subrecords(&subs)
    }

    /// Add `rec` to the top-level group for its signature, creating the group when the plugin
    /// has none. Returns true when a new group was created.
    pub fn add_to_group(&mut self, rec: Record) -> Result<bool> {
        let sig = rec.sig;
        let existing = self.groups.iter_mut().find_map(|i| match i {
            Item::Group(g) if g.group_type == 0 && g.label == sig => Some(g),
            _ => None,
        });
        if let Some(g) = existing {
            g.items.push(Item::Record(rec));
            return Ok(false);
        }
        let rank = |label: &Sig| TOP_LEVEL_ORDER.iter().position(|s| *s == label);
        // before the first known group that follows this one in the fixed order; else the end
        let at = match rank(&sig) {
            Some(mine) => self
                .groups
                .iter()
                .position(|i| match i {
                    Item::Group(g) if g.group_type == 0 => rank(&g.label).is_some_and(|r| r > mine),
                    _ => false,
                })
                .unwrap_or(self.groups.len()),
            None => self.groups.len(),
        };
        self.groups.insert(
            at,
            Item::Group(Group {
                label: sig,
                group_type: 0,
                tail: [0; 8],
                items: vec![Item::Record(rec)],
            }),
        );
        Ok(true)
    }

    /// Create a record with the next free FormID of the plugin's own index space and add it to
    /// its top-level group. `subs` are the record's subrecords. Bumps HEDR's next object ID
    /// and record count. Returns the new FormID.
    pub fn create_record(&mut self, sig: &Sig, subs: &[Subrecord]) -> Result<u32> {
        let own = u32::try_from(self.masters()?.len())?;
        if own > 0xFE {
            bail!("too many masters for a FormID index");
        }
        // the plugin's own records: any high byte at or above the master count is its own, as
        // the game reads it (some plugins hold records saved with a stale high byte)
        let mut taken = std::collections::HashSet::new();
        let mut highest = 0;
        self.for_each_record(&mut |r| {
            if r.form_id >> 24 >= own {
                let low = r.form_id & 0x00FF_FFFF;
                taken.insert(low);
                highest = highest.max(low);
            }
        });
        // HEDR's next ID is often stale (at or below records the plugin already has); start
        // after the highest own record then, so FormIDs a deleted record may have used, which
        // saves and other plugins can still refer to, aren't handed out again
        let hedr_next = self.next_object_id()?;
        let mut low = (hedr_next & 0x00FF_FFFF)
            .max(highest + 1)
            .max(FIRST_OBJECT_ID);
        while taken.contains(&low) {
            low += 1;
        }
        if low > 0x00FF_FFFF {
            bail!("no free FormID left");
        }
        let form_id = (own << 24) | low;
        // flags 0; the form version is the one the GECK writes for this game (15)
        let rec = Record::new(sig, 0, form_id, [0, 0, 0, 0, 15, 0, 0, 0], subs)?;
        let new_group = self.add_to_group(rec)?;
        // the DLC masters keep a high byte (0xFF) in HEDR's next ID: leave it as it was
        let next = (hedr_next & 0xFF00_0000) | (low + 1);
        self.update_hedr(Some(next), 1 + u32::from(new_group))?;
        Ok(form_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin_with(next: u32, groups: &[&Sig]) -> Plugin {
        let mut hedr = vec![0u8; 12];
        hedr[8..12].copy_from_slice(&next.to_le_bytes());
        let header = Record::new(
            b"TES4",
            0,
            0,
            [0; 8],
            &[
                Subrecord::new(b"HEDR", hedr),
                Subrecord::new(b"MAST", b"Base.esm\0".to_vec()),
                Subrecord::new(b"DATA", vec![0; 8]),
            ],
        )
        .unwrap();
        Plugin {
            header,
            groups: groups
                .iter()
                .map(|l| {
                    Item::Group(Group {
                        label: **l,
                        group_type: 0,
                        tail: [0; 8],
                        items: Vec::new(),
                    })
                })
                .collect(),
        }
    }

    fn labels(p: &Plugin) -> Vec<String> {
        p.groups
            .iter()
            .map(|i| match i {
                Item::Group(g) => crate::sig_str(&g.label),
                Item::Record(r) => crate::sig_str(&r.sig),
            })
            .collect()
    }

    #[test]
    fn allocates_from_hedr_and_bumps_it() {
        let mut p = plugin_with(0x0900, &[b"MISC"]);
        let edid = [Subrecord::new(b"EDID", b"A\0".to_vec())];
        let a = p.create_record(b"SCPT", &edid).unwrap();
        let b = p.create_record(b"SCPT", &edid).unwrap();
        assert_eq!((a, b), (0x0100_0900, 0x0100_0901));
        assert_eq!(p.next_object_id().unwrap(), 0x0902);
    }

    #[test]
    fn skips_taken_ids_and_reserved_range() {
        let mut p = plugin_with(0, &[]);
        let edid = [Subrecord::new(b"EDID", b"A\0".to_vec())];
        assert_eq!(p.create_record(b"SCPT", &edid).unwrap(), 0x0100_0800);
        // HEDR now says 0x801, but 0x801 is taken by a record someone added by hand
        let rec = Record::new(b"SCPT", 0, 0x0100_0801, [0; 8], &edid).unwrap();
        p.add_to_group(rec).unwrap();
        assert_eq!(p.create_record(b"SCPT", &edid).unwrap(), 0x0100_0802);
    }

    #[test]
    fn new_group_goes_in_conventional_order() {
        let mut p = plugin_with(0x0800, &[b"GLOB", b"MISC", b"QUST"]);
        p.create_record(b"SCPT", &[]).unwrap();
        assert_eq!(labels(&p), ["GLOB", "SCPT", "MISC", "QUST"]);
        // an unknown signature is appended
        let mut p = plugin_with(0x0800, &[b"GLOB"]);
        p.create_record(b"ZZZZ", &[]).unwrap();
        assert_eq!(labels(&p), ["GLOB", "ZZZZ"]);
        // a later group than anything present goes last
        let mut p = plugin_with(0x0800, &[b"GLOB"]);
        p.create_record(b"QUST", &[]).unwrap();
        assert_eq!(labels(&p), ["GLOB", "QUST"]);
    }

    #[test]
    fn own_records_with_a_stale_high_byte_are_taken() {
        // one master, so 01 is the plugin's own index; a record saved as 02000801 is its own too
        let mut p = plugin_with(0x0800, &[b"MISC"]);
        if let Item::Group(g) = &mut p.groups[0] {
            g.items.push(Item::Record(
                Record::new(b"MISC", 0, 0x0200_0801, [0; 8], &[]).unwrap(),
            ));
        }
        let fid = p.create_record(b"SCPT", &[]).unwrap();
        assert_eq!(fid, 0x0100_0802);
    }

    #[test]
    fn stale_hedr_starts_after_the_highest_own_record() {
        let mut p = plugin_with(0x0900, &[b"MISC"]);
        if let Item::Group(g) = &mut p.groups[0] {
            g.items.push(Item::Record(
                Record::new(b"MISC", 0, 0x0100_5000, [0; 8], &[]).unwrap(),
            ));
        }
        assert_eq!(p.create_record(b"SCPT", &[]).unwrap(), 0x0100_5001);
        assert_eq!(p.next_object_id().unwrap(), 0x5002);
    }

    #[test]
    fn hedr_high_byte_is_kept() {
        let mut p = plugin_with(0xFF00_0AC6, &[b"MISC"]);
        assert_eq!(p.create_record(b"SCPT", &[]).unwrap(), 0x0100_0AC6);
        assert_eq!(p.next_object_id().unwrap(), 0xFF00_0AC7);
    }
}
