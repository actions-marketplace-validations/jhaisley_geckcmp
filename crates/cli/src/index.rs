//! `geckcmp index`: a copy of a master holding only what compiling against it needs.
//!
//! Every record keeps its signature, FormID, flags and EditorID, so names and FormIDs resolve
//! as they do against the real file. On top of that a record keeps only the subrecords the
//! compiler reads from other files: the script it runs (SCRI), a placed reference's base
//! object (NAME), and a script's variables (SLSD and SCVR, plus its declaration lines, which say
//! whether a variable is a reference, an array or a string). The rest (models, text, dialogue,
//! script code) is left out. The index has the master's file name, so pointing `--data` at the
//! index folder uses it in place of the master.

use anyhow::{Context, Result};
use geckcmp_compiler::{lexer::strip_comment, VarKind};
use geckcmp_esp::{Plugin, Record, Subrecord, FLAG_COMPRESSED};
use std::path::Path;

/// Write the index of `master` into `out` (same file name). Returns (records, bytes written).
pub fn write_index(master: &Path, out: &Path) -> Result<(usize, u64)> {
    let name = master.file_name().context("master has no file name")?;
    let path = out.join(name);
    // never write over the master (or any other file) being read
    if let (Ok(src), Ok(dst)) = (master.canonicalize(), path.canonicalize()) {
        if src == dst {
            anyhow::bail!(
                "{} would be overwritten by its own index; choose another --out folder",
                master.display()
            );
        }
    }
    let mut plugin = Plugin::load(master)?;
    let header = plugin
        .header
        .subrecords()?
        .into_iter()
        .filter(|s| matches!(&s.sig, b"HEDR" | b"MAST" | b"DATA"))
        .chain([Subrecord::new(b"CNAM", b"geckcmp index\0".to_vec())])
        .collect::<Vec<_>>();
    plugin.header.flags &= !FLAG_COMPRESSED;
    plugin.header.set_subrecords(&header)?;
    let mut count = 0;
    plugin.for_each_record_mut(&mut |rec| {
        count += 1;
        let kept = strip(rec).with_context(|| format!("record {:08X}", rec.form_id))?;
        rec.flags &= !FLAG_COMPRESSED;
        rec.set_subrecords(&kept)
    })?;
    crate::create_output_dir(out)?;
    plugin.save(&path)?;
    Ok((count, std::fs::metadata(&path)?.len()))
}

fn strip(rec: &Record) -> Result<Vec<Subrecord>> {
    let subs = rec.subrecords()?;
    let placed = matches!(&rec.sig, b"REFR" | b"ACHR" | b"ACRE");
    let mut kept = Vec::new();
    for s in &subs {
        let keep = match &s.sig {
            b"EDID" | b"SCRI" => true,
            b"NAME" => placed,
            b"SLSD" | b"SCVR" => &rec.sig == b"SCPT",
            b"SCTX" if &rec.sig == b"SCPT" => {
                kept.push(Subrecord::new(b"SCTX", declarations(&s.data)));
                false
            }
            _ => false,
        };
        if keep {
            kept.push(s.clone());
        }
    }
    Ok(kept)
}

/// Only the variable declarations of a script's source (`ref rTarget`), one per line.
fn declarations(source: &[u8]) -> Vec<u8> {
    let text: String = source.iter().map(|&b| b as char).collect();
    let mut out = String::new();
    for line in text.lines() {
        let mut words = strip_comment(line).split_whitespace();
        if let (Some(kw), Some(name)) = (words.next(), words.next()) {
            if VarKind::from_keyword(kw).is_some() {
                out.push_str(kw);
                out.push(' ');
                out.push_str(name);
                out.push_str("\r\n");
            }
        }
    }
    out.chars().map(|c| c as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_refuses_to_overwrite_its_master() {
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/action-test/ActionTest.esp");
        let dir = std::env::temp_dir().join(format!("geckcmp-index-self-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let master = dir.join("M.esp");
        std::fs::copy(&fixture, &master).unwrap();
        let before = std::fs::read(&master).unwrap();
        // the same folder spelled two ways
        for out in [dir.clone(), dir.join("sub/..")] {
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            let err = write_index(&master, &out).unwrap_err();
            assert!(err.to_string().contains("overwritten"), "{err}");
        }
        assert_eq!(std::fs::read(&master).unwrap(), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn index_keeps_names_and_variables_only() {
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/action-test/ActionTest.esp");
        let out = std::env::temp_dir().join(format!("geckcmp-index-{}", std::process::id()));
        let (records, _) = write_index(&fixture, &out).unwrap();
        let index = Plugin::load(out.join("ActionTest.esp")).unwrap();
        std::fs::remove_dir_all(&out).unwrap();
        assert_eq!(records, 1);
        let mut subs = Vec::new();
        index.for_each_record(&mut |r| subs = r.subrecords().unwrap());
        let sigs: Vec<&[u8]> = subs.iter().map(|s| &s.sig[..]).collect();
        // the compiled code and header are gone; the source is down to its declaration
        assert_eq!(sigs, [&b"EDID"[..], b"SCTX", b"SLSD", b"SCVR"]);
        assert_eq!(subs[1].data, b"short iCount\r\n");
    }
}
