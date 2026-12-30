//! A plugin together with its masters: EditorID lookup and record access, with every FormID
//! expressed in the target plugin's own index space (high byte = index into its master list,
//! or the master count for its own new records). That is the space SCRO entries use.

use crate::{Plugin, Record, Sig};
use anyhow::{bail, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormInfo {
    /// FormID in the target plugin's index space.
    pub form_id: u32,
    pub sig: Sig,
}

pub struct LoadOrder {
    /// Masters in the target's master order, then the target itself, then any extra files
    /// loaded alongside (see `load_with`). A master's position is its index in the target's
    /// FormID space, and the target's is the master count.
    pub files: Vec<(String, Plugin)>,
    /// Position of the target in `files`.
    target: usize,
    /// Every form with an EditorID, in load order (the last one wins a lookup).
    by_edid: HashMap<String, Vec<FormInfo>>,
    /// target-space FormID -> (file index, path to the record inside that file)
    by_fid: HashMap<u32, (usize, Vec<usize>)>,
    /// per file: its own master index -> target file index
    remaps: Vec<Vec<usize>>,
}

/// Remap entry for a file the target plugin doesn't list as a master.
const UNLISTED: usize = usize::MAX;

impl LoadOrder {
    /// Load `target` and its masters, which are looked up next to it, then in `data_dirs`.
    pub fn load(target: impl AsRef<Path>, data_dirs: &[PathBuf]) -> Result<Self> {
        Self::load_with(target, data_dirs, &[])
    }

    /// Like `load`, also loading `extra` files that aren't masters of the target, as the GECK
    /// does with every active file. Only their records that fall in a master's FormID space
    /// count (the pre-order packs add records to FalloutNV.esm's space that way); their own
    /// new records stay out of the target's reach. Extras the target lists as masters are
    /// loaded once, as masters.
    pub fn load_with(
        target: impl AsRef<Path>,
        data_dirs: &[PathBuf],
        extra: &[String],
    ) -> Result<Self> {
        let target = target.as_ref();
        let plugin = Plugin::load(target)?;
        let mut files = Vec::new();
        let masters = plugin.masters()?;
        for name in &masters {
            let path = find_file(name, target, data_dirs)?;
            files.push((name.clone(), Plugin::load(&path)?));
        }
        let own = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut extras = Vec::new();
        for name in extra {
            let listed = masters
                .iter()
                .chain([&own])
                .any(|m| m.eq_ignore_ascii_case(name));
            if !listed {
                let path = find_file(name, target, data_dirs)?;
                extras.push((name.clone(), Plugin::load(&path)?));
            }
        }
        files.push((own, plugin));
        Self::from_parts(files, extras)
    }

    /// `files`: the masters in the target's order, then the target (last).
    pub fn from_files(files: Vec<(String, Plugin)>) -> Result<Self> {
        Self::from_parts(files, Vec::new())
    }

    /// The masters and target (`files`, target last), plus extra files loaded alongside.
    pub fn from_parts(files: Vec<(String, Plugin)>, extras: Vec<(String, Plugin)>) -> Result<Self> {
        if files.is_empty() {
            bail!("a load order needs at least the target plugin");
        }
        let target = files.len() - 1;
        // position in the target's FormID space, for the masters and the target only
        let space: HashMap<String, usize> = files
            .iter()
            .enumerate()
            .map(|(i, (n, _))| (n.to_lowercase(), i))
            .collect();
        let mut files = files;
        files.extend(extras);
        // masters, then extras, then the target, so the target's own records win
        let order: Vec<usize> = (0..target)
            .chain(target + 1..files.len())
            .chain([target])
            .collect();
        let mut by_edid: HashMap<String, Vec<FormInfo>> = HashMap::new();
        let mut by_fid = HashMap::new();
        // target-space FormID -> the EditorID key it is currently listed under
        let mut edid_of: HashMap<u32, String> = HashMap::new();
        let mut remaps = vec![Vec::new(); files.len()];
        for &file_idx in &order {
            let plugin = &files[file_idx].1;
            // map this file's own index space to the target's
            let masters = plugin.masters()?;
            let mut remap = Vec::with_capacity(masters.len() + 1);
            for m in &masters {
                // a master's own master that the target doesn't list: the target can't
                // reference its forms, so they stay out of reach
                remap.push(space.get(&m.to_lowercase()).copied().unwrap_or(UNLISTED));
            }
            // an extra file's own records are out of reach too
            remap.push(if file_idx <= target {
                file_idx
            } else {
                UNLISTED
            });
            remaps[file_idx] = remap.clone();
            let mut path = Vec::new();
            index_items(&plugin.groups, &mut path, 0, &mut |rec, p| {
                let hi = (rec.form_id >> 24) as usize;
                let Some(&t) = remap.get(hi.min(remap.len() - 1)) else {
                    return Ok(());
                };
                if t == UNLISTED {
                    return Ok(());
                }
                let fid = (rec.form_id & 0x00FF_FFFF) | ((t as u32) << 24);
                by_fid.insert(fid, (file_idx, p.to_vec()));
                // an override replaces the form it overrides, even if it renames it
                let edid = rec.editor_id()?.map(|e| e.to_ascii_lowercase());
                if let Some(old) = edid_of.get(&fid) {
                    if edid.as_ref() != Some(old) {
                        if let Some(forms) = by_edid.get_mut(old) {
                            forms.retain(|f| f.form_id != fid);
                        }
                        edid_of.remove(&fid);
                    }
                }
                if let Some(edid) = edid {
                    let info = FormInfo {
                        form_id: fid,
                        sig: rec.sig,
                    };
                    let forms = by_edid.entry(edid.clone()).or_default();
                    // another form with the same EditorID adds to the list
                    forms.retain(|f| f.form_id != fid);
                    forms.push(info);
                    edid_of.insert(fid, edid);
                }
                Ok(())
            })?;
        }
        Ok(Self {
            files,
            target,
            by_edid,
            by_fid,
            remaps,
        })
    }

    /// The target plugin.
    pub fn target(&self) -> &Plugin {
        &self.files[self.target].1
    }

    /// The target's position in `files`, which is also its index in its own FormID space.
    pub fn target_index(&self) -> usize {
        self.target
    }

    /// Look an EditorID up (case-insensitive), as the GECK does when compiling.
    pub fn lookup(&self, edid: &str) -> Option<FormInfo> {
        self.by_edid
            .get(&edid.to_ascii_lowercase())?
            .last()
            .copied()
    }

    /// Every form with this EditorID (several files can define one each), in load order.
    pub fn lookup_all(&self, edid: &str) -> &[FormInfo] {
        self.by_edid
            .get(&edid.to_ascii_lowercase())
            .map_or(&[], |v| v.as_slice())
    }

    /// The winning record for a target-space FormID.
    pub fn record(&self, form_id: u32) -> Option<&Record> {
        self.record_in(form_id).map(|(_, r)| r)
    }

    /// Convert a FormID stored inside file `file` (e.g. in a subrecord) to the target's space.
    /// `None` when it belongs to a file the target doesn't list: the target can't reference it.
    pub fn to_target(&self, file: usize, raw: u32) -> Option<u32> {
        let remap = &self.remaps[file];
        let hi = ((raw >> 24) as usize).min(remap.len() - 1);
        match remap[hi] {
            UNLISTED => None,
            t => Some((raw & 0x00FF_FFFF) | ((t as u32) << 24)),
        }
    }

    /// Like `to_target`, but a FormID out of reach becomes a placeholder with high byte 0xFF
    /// that matches no real reference. For comparing against stored data only, never writing.
    pub fn to_target_or_placeholder(&self, file: usize, raw: u32) -> u32 {
        self.to_target(file, raw)
            .unwrap_or((raw & 0x00FF_FFFF) | 0xFF00_0000)
    }

    /// The winning record for a target-space FormID, with the index of the file holding it.
    pub fn record_in(&self, form_id: u32) -> Option<(usize, &Record)> {
        let (file, path) = self.by_fid.get(&form_id)?;
        let mut items = &self.files[*file].1.groups;
        let mut found = None;
        for (depth, &i) in path.iter().enumerate() {
            match &items[i] {
                crate::Item::Group(g) => items = &g.items,
                crate::Item::Record(r) if depth + 1 == path.len() => found = Some((*file, r)),
                crate::Item::Record(_) => return None,
            }
        }
        found
    }
}

fn index_items(
    items: &[crate::Item],
    path: &mut Vec<usize>,
    depth: usize,
    f: &mut dyn FnMut(&Record, &[usize]) -> Result<()>,
) -> Result<()> {
    if depth > crate::MAX_GROUP_DEPTH {
        bail!(
            "groups nested deeper than {} levels",
            crate::MAX_GROUP_DEPTH
        );
    }
    for (i, item) in items.iter().enumerate() {
        path.push(i);
        match item {
            crate::Item::Record(r) => f(r, path)?,
            crate::Item::Group(g) => index_items(&g.items, path, depth + 1, f)?,
        }
        path.pop();
    }
    Ok(())
}

fn find_file(name: &str, target: &Path, data_dirs: &[PathBuf]) -> Result<PathBuf> {
    let mut dirs: Vec<PathBuf> = target.parent().map(Path::to_path_buf).into_iter().collect();
    dirs.extend(data_dirs.iter().cloned());
    if let Some(p) = dirs.iter().find_map(|d| file_in(d, name)) {
        return Ok(p);
    }
    bail!("master {name} not found next to the plugin or in the data folders")
}

/// `name` in `dir`, matching its case or not: plugins list masters in any case, and only some
/// file systems ignore it.
pub fn file_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.is_file() {
        return Some(exact);
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
        .filter(|p| p.is_file())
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

    fn record(sig: &Sig, fid: u32, body: &[u8]) -> Vec<u8> {
        let mut v = sig.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&fid.to_le_bytes());
        v.extend_from_slice(&[0; 8]);
        v.extend_from_slice(body);
        v
    }

    /// A plugin with `masters` and one MISC group holding `(editor id, FormID)` records.
    fn plugin(masters: &[&str], records: &[(&str, u32)]) -> Plugin {
        let mut hdr = sub(b"HEDR", &[0; 12]);
        for m in masters {
            hdr.extend(sub(b"MAST", format!("{m}\0").as_bytes()));
            hdr.extend(sub(b"DATA", &[0; 8]));
        }
        let mut out = record(b"TES4", 0, &hdr);
        let mut children = Vec::new();
        for (edid, fid) in records {
            children.extend(record(
                b"MISC",
                *fid,
                &sub(b"EDID", format!("{edid}\0").as_bytes()),
            ));
        }
        out.extend_from_slice(b"GRUP");
        out.extend_from_slice(&((24 + children.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"MISC");
        out.extend_from_slice(&[0; 12]);
        out.extend(children);
        Plugin::parse(&out).unwrap()
    }

    #[test]
    fn extra_files_add_only_records_in_a_masters_space() {
        let base = plugin(&[], &[("BaseThing", 0x0000_0900)]);
        // a pack: one record added to Base.esm's space, one of its own
        let pack = plugin(
            &["Base.esm"],
            &[("PackInjected", 0x0000_0A00), ("PackOwn", 0x0100_0800)],
        );
        let modp = plugin(&["Base.esm"], &[("ModThing", 0x0100_0800)]);
        let lo = LoadOrder::from_parts(
            vec![("Base.esm".into(), base), ("Mod.esp".into(), modp)],
            vec![("Pack.esm".into(), pack)],
        )
        .unwrap();
        assert_eq!(lo.target_index(), 1);
        assert_eq!(lo.lookup("PackInjected").unwrap().form_id, 0x0000_0A00);
        assert!(
            lo.lookup("PackOwn").is_none(),
            "the pack's own records are out of reach"
        );
        // the target's own records keep its index, and win over the pack's same low bytes
        assert_eq!(lo.lookup("ModThing").unwrap().form_id, 0x0100_0800);
        let rec = lo.record(0x0100_0800).unwrap();
        assert_eq!(rec.editor_id().unwrap().as_deref(), Some("ModThing"));
        assert_eq!(lo.to_target(2, 0x0100_0800), None);
        assert_eq!(lo.to_target(2, 0x0000_0A00), Some(0x0000_0A00));
        assert_eq!(lo.to_target_or_placeholder(2, 0x0100_0800) >> 24, 0xFF);
    }

    #[test]
    fn empty_load_order_is_an_error() {
        assert!(LoadOrder::from_files(Vec::new()).is_err());
    }

    #[test]
    fn renamed_override_drops_the_old_editor_id() {
        let base = plugin(&[], &[("OldName", 0x0000_0900)]);
        let modp = plugin(&["Base.esm"], &[("NewName", 0x0000_0900)]);
        let lo = LoadOrder::from_files(vec![("Base.esm".into(), base), ("Mod.esp".into(), modp)])
            .unwrap();
        assert!(lo.lookup("OldName").is_none());
        assert_eq!(lo.lookup("newname").unwrap().form_id, 0x0000_0900);
    }

    #[test]
    fn editor_ids_fold_ascii_case() {
        let base = plugin(&[], &[("MixedCase", 0x0000_0900)]);
        let lo = LoadOrder::from_files(vec![("Base.esm".into(), base)]).unwrap();
        assert!(lo.lookup("mixedCASE").is_some());
        assert!(lo.lookup("Mixed").is_none());
    }

    #[test]
    fn file_found_in_any_case() {
        let dir = std::env::temp_dir().join(format!("geckcmp-case-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("FalloutNV.esm"), b"").unwrap();
        let found = file_in(&dir, "falloutnv.esm").is_some_and(|p| p.is_file());
        let missing = file_in(&dir, "DeadMoney.esm");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(found);
        assert_eq!(missing, None);
    }
}
