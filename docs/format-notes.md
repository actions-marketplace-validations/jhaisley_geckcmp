# Format notes

Observations from GECK-compiled scripts in the vanilla masters, in our own words. These are the
facts geckcmp has to reproduce, or deliberately ignore.

## Plugins

- Records are `sig, size, flags, formid, vc info (4), form version (2), unknown (2)`, then the body.
  Groups are `GRUP, size (including the 24-byte header), label, type, stamp and unknowns (8)`.
- Flag `0x00040000` means the body is a u32 decompressed size plus a zlib stream. A few vanilla
  records (e.g. DeadMoney.esm `00150FC0`) have a bad zlib checksum; inflating the raw deflate
  stream works.
- Rewriting the six vanilla masters unchanged reproduces them byte for byte.

## Scripts (SCPT)

- FalloutNV.esm has 2,576 scripts, none compressed. Subrecord order:
  `EDID SCHR SCDA SCTX`, then per local variable `SLSD SCVR`, then the references (`SCRO`, or
  `SCRV` for a reference held in a local variable), in reference-index order.
- SCHR (20 bytes): unused u32, reference count u32, compiled size u32, last variable index u32,
  script type u16 (0 object, 1 quest, 0x100 effect), flags u16 (1 = enabled).
- SLSD (24 bytes): index u32, 12 unused bytes, flags u8 (1 = integer/short/long/ref? to confirm),
  7 trailing bytes. The trailing bytes are uninitialized memory in the GECK
  (they contain fragments of other strings), so comparisons must mask them.
- The player reference `0x14` (PlayerRef) is hardcoded in the game, not a record in the master;
  the compiler must know such built-in forms itself.
