//! Creating script records for `.gek` sources that have none yet.

use anyhow::{bail, Result};
use geckcmp_esp::loadorder::LoadOrder;
use geckcmp_esp::{Plugin, Subrecord};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const SCRIPT_OBJECT: u16 = 0;
const SCRIPT_QUEST: u16 = 1;
const SCRIPT_EFFECT: u16 = 0x100;

/// The `.gek` files in `dir` that are script-record sources: stems without a `.<digits>`
/// suffix (those are embedded-script sources), as (stem, text).
fn script_sources(dir: &Path) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gek"))
        {
            continue;
        }
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        // an EditorID is letters, digits and underscores; `Name.0` and the like are not scripts
        if stem.is_empty() || !stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let bytes = std::fs::read(&path)?;
        out.push((stem, bytes.iter().map(|&b| b as char).collect()));
    }
    out.sort();
    Ok(out)
}

/// The script type for a new record: `; geckcmp: quest|object|effect` forces one, else an
/// effect script is recognized by its `ScriptEffectStart/Update/Finish` block, else object.
pub fn script_type(source: &str) -> Result<u16> {
    let mut effect = false;
    for line in source.lines() {
        let line = line.trim().to_lowercase();
        if let Some(comment) = line.strip_prefix(';') {
            if let Some(kind) = comment.trim().strip_prefix("geckcmp:") {
                return match kind.trim() {
                    "object" => Ok(SCRIPT_OBJECT),
                    "quest" => Ok(SCRIPT_QUEST),
                    "effect" => Ok(SCRIPT_EFFECT),
                    other => bail!("unknown script type `{other}` (use object, quest or effect)"),
                };
            }
        } else if let Some(rest) = line.strip_prefix("begin") {
            if rest.starts_with(char::is_whitespace)
                && rest.trim_start().starts_with("scripteffect")
            {
                effect = true;
            }
        }
    }
    Ok(if effect { SCRIPT_EFFECT } else { SCRIPT_OBJECT })
}

/// Create a record in `current` for every script source in `dir` whose EditorID no record of
/// the plugin has. Returns (EditorID, FormID) per new record. Refuses, before changing
/// anything, an EditorID that a master or a non-script record already owns.
pub fn create_missing(
    current: &mut Plugin,
    name: &str,
    dir: &Path,
    find: &dyn Fn(&str) -> Result<PathBuf>,
    extras: &[(String, Plugin)],
) -> Result<Vec<(String, u32)>> {
    let sources = script_sources(dir)?;
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let mut own: HashMap<String, [u8; 4]> = HashMap::new();
    let mut bad = Vec::new();
    current.for_each_record(&mut |r| {
        if let Ok(Some(e)) = r.editor_id() {
            own.insert(e.to_lowercase(), r.sig);
        }
    });
    let mut masters = Vec::new();
    for m in current.masters()? {
        let path = find(&m).map_err(|_| anyhow::anyhow!("master {m} not found"))?;
        masters.push((m, Plugin::load(path)?));
    }
    masters.push((name.to_string(), current.clone()));
    let lo = LoadOrder::from_parts(masters, extras.to_vec())?;
    let mut missing = Vec::new();
    for (id, text) in &sources {
        if let Some(sig) = own.get(&id.to_lowercase()) {
            if sig != b"SCPT" {
                bad.push(format!(
                    "{id} is a {} record in {name}, not a script",
                    geckcmp_esp::sig_str(sig)
                ));
            }
            continue;
        }
        if let Some(info) = lo.lookup_all(id).last() {
            let file = lo
                .record_in(info.form_id)
                .map_or("a master", |(i, _)| lo.files[i].0.as_str());
            bad.push(if &info.sig == b"SCPT" {
                format!("{id} is defined in {file}; override it in the plugin first")
            } else {
                format!(
                    "{id} is already a {} record in {file}, not a script",
                    geckcmp_esp::sig_str(&info.sig)
                )
            });
            continue;
        }
        match script_type(text) {
            Ok(t) => missing.push((id.clone(), t)),
            Err(e) => bad.push(format!("{id}: {e}")),
        }
    }
    if !bad.is_empty() {
        for b in &bad {
            eprintln!("error: {b}");
        }
        bail!("{} script source(s) cannot get a new record", bad.len());
    }
    let mut created = Vec::new();
    for (id, kind) in missing {
        // an empty enabled script of the right type; `compile_into` fills in the rest
        let mut schr = vec![0u8; 20];
        schr[16..18].copy_from_slice(&kind.to_le_bytes());
        schr[18..20].copy_from_slice(&1u16.to_le_bytes());
        let mut edid = id.as_bytes().to_vec();
        edid.push(0);
        let fid = current.create_record(
            b"SCPT",
            &[Subrecord::new(b"EDID", edid), Subrecord::new(b"SCHR", schr)],
        )?;
        created.push((id, fid));
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile, Files, Mode};
    use geckcmp_esp::Item;

    const TABLES: &str = r#"{
  "source": "synthetic", "default_parse_va": 0, "console": [],
  "script": [{"name": "call", "short_name": "", "opcode": 5000, "needs_parent": 0,
    "params": [], "parse_va": 0, "has_eval": false, "flags": 0, "parse": {"special": "call"}}],
  "blocks": [
    {"name": "GameMode", "short_name": "", "opcode": 0, "needs_parent": 0, "params": [],
     "parse_va": 0, "has_eval": false, "flags": 0, "parse": "vanilla"},
    {"name": "ScriptEffectStart", "short_name": "", "opcode": 1, "needs_parent": 0, "params": [],
     "parse_va": 0, "has_eval": false, "flags": 0, "parse": "vanilla"}
  ],
  "blocks_va": 0, "enums": {"5": ["Synthetic"]}
}"#;

    fn gek(id: &str, body: &str) -> (String, String) {
        (
            format!("{id}.gek"),
            format!("scn {id}\n\n{body}").replace('\n', "\r\n"),
        )
    }

    struct Run {
        result: Result<()>,
        out: Option<Plugin>,
        dry_out_exists: bool,
        orig_bytes: Vec<u8>,
        in_bytes_after: Vec<u8>,
    }

    /// Compile `files` into a copy of the action-test plugin (after `tweak`), in a scratch
    /// folder. With `out`, writes to Out.esp, else rewrites the plugin in place.
    fn run(files: &[(String, String)], tweak: impl FnOnce(&mut Plugin), mode: Mode) -> Run {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/action-test");
        let dir = std::env::temp_dir().join(format!(
            "geckcmp-new-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let mut plugin = Plugin::load(here.join("ActionTest.esp")).unwrap();
        tweak(&mut plugin);
        plugin.save(dir.join("Test.esp")).unwrap();
        let orig_bytes = std::fs::read(dir.join("Test.esp")).unwrap();
        for (n, t) in files {
            std::fs::write(src.join(n), t).unwrap();
        }
        std::fs::write(dir.join("tables.json"), TABLES).unwrap();
        let result = compile(
            &dir.join("Test.esp"),
            Some(&src),
            &Files {
                data: &[],
                extra: &[],
            },
            Some(dir.join("tables.json")),
            Some(&dir.join("Out.esp")),
            mode,
        );
        let out = Plugin::load(dir.join("Out.esp")).ok();
        let in_bytes_after = std::fs::read(dir.join("Test.esp")).unwrap();
        let dry_out_exists = dir.join("Out.esp").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        Run {
            result,
            out,
            dry_out_exists,
            orig_bytes,
            in_bytes_after,
        }
    }

    fn find<'a>(p: &'a Plugin, edid: &str) -> Option<&'a geckcmp_esp::Record> {
        let mut found = None;
        p.for_each_record(&mut |r| {
            if r.editor_id().unwrap().as_deref() == Some(edid) {
                found = Some(r);
            }
        });
        found
    }

    fn sub(r: &geckcmp_esp::Record, sig: &[u8; 4]) -> Option<Vec<u8>> {
        r.subrecords()
            .unwrap()
            .into_iter()
            .find(|s| &s.sig == sig)
            .map(|s| s.data)
    }

    fn type_of(r: &geckcmp_esp::Record) -> u16 {
        let schr = sub(r, b"SCHR").unwrap();
        u16::from_le_bytes([schr[16], schr[17]])
    }

    fn own_index(p: &Plugin) -> u32 {
        p.masters().unwrap().len() as u32
    }

    fn group_labels(p: &Plugin) -> Vec<String> {
        p.groups
            .iter()
            .filter_map(|i| match i {
                Item::Group(g) => Some(geckcmp_esp::sig_str(&g.label)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn orphan_source_gets_a_record_and_bumps_hedr() {
        let before = Plugin::load(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/action-test/ActionTest.esp"),
        )
        .unwrap();
        let next = before.next_object_id().unwrap();
        let r = run(
            &[gek(
                "BrandNew",
                "short iCount\n\nbegin GameMode\n\tset iCount to 1\nend\n",
            )],
            |_| {},
            Mode::default(),
        );
        r.result.unwrap();
        let out = r.out.unwrap();
        let rec = find(&out, "BrandNew").expect("record created");
        let low = next.max(0x800);
        assert_eq!(rec.form_id, (own_index(&out) << 24) | low);
        assert_eq!(out.next_object_id().unwrap(), low + 1);
        assert_eq!(rec.flags, 0);
        assert_eq!(type_of(rec), 0);
        assert!(!sub(rec, b"SCDA").unwrap().is_empty());
        assert!(sub(rec, b"SCTX").unwrap().starts_with(b"scn BrandNew"));
        assert_eq!(sub(rec, b"SCVR").unwrap(), b"iCount\0");
    }

    #[test]
    fn missing_group_is_created_in_order() {
        let r = run(
            &[gek("Fresh", "begin GameMode\nend\n")],
            |p| {
                // a plugin with only a MISC group
                p.groups.clear();
                p.groups.push(Item::Group(geckcmp_esp::Group {
                    label: *b"MISC",
                    group_type: 0,
                    tail: [0; 8],
                    items: Vec::new(),
                }));
            },
            Mode::default(),
        );
        r.result.unwrap();
        let out = r.out.unwrap();
        assert_eq!(group_labels(&out), ["SCPT", "MISC"]);
        assert!(find(&out, "Fresh").is_some());
    }

    #[test]
    fn quest_and_effect_types() {
        let r = run(
            &[
                gek("AsQuest", "; geckcmp: quest\nbegin GameMode\nend\n"),
                gek("AsEffect", "begin ScriptEffectStart\nend\n"),
                gek(
                    "ForcedObject",
                    "; geckcmp: object\nbegin ScriptEffectStart\nend\n",
                ),
                gek("Plain", "begin GameMode\nend\n"),
            ],
            |_| {},
            Mode::default(),
        );
        r.result.unwrap();
        let out = r.out.unwrap();
        assert_eq!(type_of(find(&out, "AsQuest").unwrap()), 1);
        assert_eq!(type_of(find(&out, "AsEffect").unwrap()), 0x100);
        assert_eq!(type_of(find(&out, "ForcedObject").unwrap()), 0);
        assert_eq!(type_of(find(&out, "Plain").unwrap()), 0);
        // three new records, three new FormIDs
        let ids: std::collections::HashSet<u32> = ["AsQuest", "AsEffect", "ForcedObject", "Plain"]
            .iter()
            .map(|n| find(&out, n).unwrap().form_id)
            .collect();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn unknown_type_directive_errors() {
        let r = run(
            &[gek("Odd", "; geckcmp: weird\nbegin GameMode\nend\n")],
            |_| {},
            Mode::default(),
        );
        assert!(r.result.is_err());
        assert!(!r.dry_out_exists);
    }

    #[test]
    fn another_script_can_call_the_new_one() {
        let r = run(
            &[
                gek("NewFn", "begin GameMode\nend\n"),
                gek("Caller", "begin GameMode\n\tcall NewFn\nend\n"),
            ],
            |p| {
                // the caller has a record already; only NewFn is new
                p.create_record(b"SCPT", &[Subrecord::new(b"EDID", b"Caller\0".to_vec())])
                    .unwrap();
            },
            Mode::default(),
        );
        r.result.unwrap();
        let out = r.out.unwrap();
        let new_fn = find(&out, "NewFn").unwrap().form_id;
        let caller = find(&out, "Caller").unwrap();
        let refs: Vec<u32> = caller
            .subrecords()
            .unwrap()
            .iter()
            .filter(|s| &s.sig == b"SCRO")
            .map(|s| u32::from_le_bytes(s.data[..4].try_into().unwrap()))
            .collect();
        assert_eq!(refs, vec![new_fn]);
    }

    #[test]
    fn editor_id_of_a_non_script_record_errors() {
        let r = run(
            &[gek("Taken", "begin GameMode\nend\n")],
            |p| {
                p.create_record(b"MISC", &[Subrecord::new(b"EDID", b"Taken\0".to_vec())])
                    .unwrap();
            },
            Mode::default(),
        );
        let err = r.result.unwrap_err().to_string();
        assert!(err.contains("cannot get a new record"), "{err}");
        assert!(!r.dry_out_exists);
    }

    #[test]
    fn numbered_stems_are_not_script_sources() {
        // `X.<n>.gek` is an embedded script's source, never a new script record: with no
        // record of that name holding embedded scripts, the compile stops instead
        let r = run(
            &[
                gek("Real", "begin GameMode\nend\n"),
                ("NoSuchTerminal.0.gek".into(), "scn x\r\n".into()),
                ("0014DDD7.2.gek".into(), "scn x\r\n".into()),
            ],
            |_| {},
            Mode::default(),
        );
        let err = r.result.unwrap_err().to_string();
        assert!(err.contains("nosuchterminal.<n>.gek"), "{err}");
        assert!(err.contains("0014ddd7.<n>.gek"), "{err}");
        assert!(r.out.is_none(), "nothing is written");
    }

    #[test]
    fn dry_run_creates_nothing_on_disk() {
        let r = run(
            &[gek("Ghost", "begin GameMode\nend\n")],
            |_| {},
            Mode {
                dry_run: true,
                ..Mode::default()
            },
        );
        r.result.unwrap();
        assert!(!r.dry_out_exists, "dry run wrote the output");
        assert_eq!(r.orig_bytes, r.in_bytes_after);
    }

    fn bare_plugin(masters: &[&str]) -> Plugin {
        let mut subs = vec![Subrecord::new(b"HEDR", vec![0; 12])];
        for m in masters {
            subs.push(Subrecord::new(b"MAST", format!("{m}\0").into_bytes()));
            subs.push(Subrecord::new(b"DATA", vec![0; 8]));
        }
        Plugin {
            header: geckcmp_esp::Record::new(b"TES4", 0, 0, [0; 8], &subs).unwrap(),
            groups: Vec::new(),
        }
    }

    #[test]
    fn script_owned_by_a_master_is_an_override_case() {
        let dir = std::env::temp_dir().join(format!("geckcmp-ovr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut base = bare_plugin(&[]);
        base.create_record(
            b"SCPT",
            &[Subrecord::new(b"EDID", b"BaseScript\0".to_vec())],
        )
        .unwrap();
        base.create_record(b"MISC", &[Subrecord::new(b"EDID", b"BaseThing\0".to_vec())])
            .unwrap();
        base.save(dir.join("Base.esm")).unwrap();
        std::fs::write(dir.join("BaseScript.gek"), "scn BaseScript\r\n").unwrap();
        let find = |m: &str| Ok(dir.join(m));
        let mut p = bare_plugin(&["Base.esm"]);
        let err = create_missing(&mut p, "Mod.esp", &dir, &find, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("cannot get a new record"), "{err}");
        assert!(find_edid(&p, "BaseScript").is_none(), "nothing was created");

        // a master's non-script record is refused too
        std::fs::remove_file(dir.join("BaseScript.gek")).unwrap();
        std::fs::write(dir.join("BaseThing.gek"), "scn BaseThing\r\n").unwrap();
        assert!(create_missing(&mut p, "Mod.esp", &dir, &find, &[]).is_err());

        // a plugin that already overrides the master's script needs no new record
        std::fs::remove_file(dir.join("BaseThing.gek")).unwrap();
        std::fs::write(dir.join("BaseScript.gek"), "scn BaseScript\r\n").unwrap();
        let rec = geckcmp_esp::Record::new(
            b"SCPT",
            0,
            0x0000_0800,
            [0; 8],
            &[Subrecord::new(b"EDID", b"BaseScript\0".to_vec())],
        )
        .unwrap();
        p.add_to_group(rec).unwrap();
        let made = create_missing(&mut p, "Mod.esp", &dir, &find, &[]).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(made.is_empty());
    }

    fn find_edid<'a>(p: &'a Plugin, edid: &str) -> Option<&'a geckcmp_esp::Record> {
        find(p, edid)
    }
}
