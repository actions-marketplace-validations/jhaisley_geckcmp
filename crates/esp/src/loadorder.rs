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
    /// Masters in the target's master order, then the target itself (last).
    pub files: Vec<(String, Plugin)>,
    by_edid: HashMap<String, FormInfo>,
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
        let target = target.as_ref();
        let plugin = Plugin::load(target)?;
        let mut files = Vec::new();
        for name in plugin.masters()? {
            let path = find_file(&name, target, data_dirs)?;
            files.push((name, Plugin::load(&path)?));
        }
        let own = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        files.push((own, plugin));
        Self::from_files(files)
    }

    pub fn from_files(files: Vec<(String, Plugin)>) -> Result<Self> {
        let target_index: HashMap<String, usize> = files
            .iter()
            .enumerate()
            .map(|(i, (n, _))| (n.to_lowercase(), i))
            .collect();
        let mut by_edid = HashMap::new();
        let mut by_fid = HashMap::new();
        let mut remaps = Vec::new();
        for (file_idx, (_, plugin)) in files.iter().enumerate() {
            // map this file's own index space to the target's
            let masters = plugin.masters()?;
            let mut remap = Vec::with_capacity(masters.len() + 1);
            for m in &masters {
                // a master's own master that the target doesn't list: the target can't
                // reference its forms, so they stay out of reach
                remap.push(
                    target_index
                        .get(&m.to_lowercase())
                        .copied()
                        .unwrap_or(UNLISTED),
                );
            }
            remap.push(file_idx);
            remaps.push(remap.clone());
            let mut path = Vec::new();
            index_items(&plugin.groups, &mut path, &mut |rec, p| {
                let hi = (rec.form_id >> 24) as usize;
                let Some(&t) = remap.get(hi.min(remap.len() - 1)) else {
                    return Ok(());
                };
                if t == UNLISTED {
                    return Ok(());
                }
                let fid = (rec.form_id & 0x00FF_FFFF) | ((t as u32) << 24);
                by_fid.insert(fid, (file_idx, p.to_vec()));
                if let Some(edid) = rec.editor_id()? {
                    by_edid.insert(
                        edid.to_lowercase(),
                        FormInfo {
                            form_id: fid,
                            sig: rec.sig,
                        },
                    );
                }
                Ok(())
            })?;
        }
        Ok(Self {
            files,
            by_edid,
            by_fid,
            remaps,
        })
    }

    /// The target plugin (last file).
    pub fn target(&self) -> &Plugin {
        &self.files.last().unwrap().1
    }

    /// Look an EditorID up (case-insensitive), as the GECK does when compiling.
    pub fn lookup(&self, edid: &str) -> Option<FormInfo> {
        self.by_edid.get(&edid.to_lowercase()).copied()
    }

    /// The winning record for a target-space FormID.
    pub fn record(&self, form_id: u32) -> Option<&Record> {
        self.record_in(form_id).map(|(_, r)| r)
    }

    /// Convert a FormID stored inside file `file` (e.g. in a subrecord) to the target's space.
    /// A FormID from a file the target doesn't list maps outside the target's space.
    pub fn to_target(&self, file: usize, raw: u32) -> u32 {
        let remap = &self.remaps[file];
        let hi = ((raw >> 24) as usize).min(remap.len() - 1);
        let t = if remap[hi] == UNLISTED {
            0xFF
        } else {
            remap[hi] as u32
        };
        (raw & 0x00FF_FFFF) | (t << 24)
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
    f: &mut dyn FnMut(&Record, &[usize]) -> Result<()>,
) -> Result<()> {
    for (i, item) in items.iter().enumerate() {
        path.push(i);
        match item {
            crate::Item::Record(r) => f(r, path)?,
            crate::Item::Group(g) => index_items(&g.items, path, f)?,
        }
        path.pop();
    }
    Ok(())
}

fn find_file(name: &str, target: &Path, data_dirs: &[PathBuf]) -> Result<PathBuf> {
    let mut dirs: Vec<PathBuf> = target.parent().map(Path::to_path_buf).into_iter().collect();
    dirs.extend(data_dirs.iter().cloned());
    for d in &dirs {
        let p = d.join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    bail!("master {name} not found next to the plugin or in the data folders")
}
