//! Tests against the user's installed game files. Skipped by default; run with
//! `GECKCMP_DATA=<Fallout New Vegas\Data> cargo test -- --ignored`.

use geckcmp_esp::{loadorder::LoadOrder, Plugin};
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    PathBuf::from(
        std::env::var("GECKCMP_DATA").expect("set GECKCMP_DATA to the game's Data folder"),
    )
}

#[test]
#[ignore]
fn masters_round_trip_byte_identical() {
    for name in [
        "FalloutNV.esm",
        "DeadMoney.esm",
        "HonestHearts.esm",
        "OldWorldBlues.esm",
        "LonesomeRoad.esm",
        "GunRunnersArsenal.esm",
    ] {
        let path = data_dir().join(name);
        let bytes = std::fs::read(&path).unwrap();
        let plugin = Plugin::parse(&bytes).unwrap();
        assert!(
            plugin.to_bytes().unwrap() == bytes,
            "{name} did not round-trip"
        );
    }
}

#[test]
#[ignore]
fn load_order_resolves_editor_ids() {
    let lo = LoadOrder::load(data_dir().join("DeadMoney.esm"), &[data_dir()]).unwrap();
    let kimball = lo.lookup("vhdkimballref").expect("VHDKimballREF");
    assert_eq!(kimball.form_id, 0x0012_FCD2); // FalloutNV.esm is master 0
    let mut scripts = 0;
    lo.target()
        .for_each_record(&mut |r| scripts += usize::from(&r.sig == b"SCPT"));
    assert!(scripts > 100);
}
