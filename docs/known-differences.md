# Known differences

`geckcmp verify FalloutNV.esm`: **2,570 of 2,576** vanilla scripts compile byte-identical to the
GECK (bytecode, variables, references and header). The remaining six:

| Script | Cause | Status |
|---|---|---|
| CGTutorialSCRIPT, VCGTutorialSCRIPT | `GetPCMiscStat "Times Addicted"`: a quoted misc-stat name; needs the misc-stat name table | to do |
| VNelsonHostageRestrain | a bare expression as a statement (`getfurnituremarkerid == 26`) | to do |
| VCG04ActivatorScript | a line of backticks, which the GECK ignores | to do |
| GomorrahHotelDoorScript | `ref.var` on a reference whose base script lookup fails | to investigate |
| VHDKimballSpeechSCRIPT | the reference list holds the same form twice and the GECK picks the later copy for one call in the middle of an expression; the rule for which copy it picks is not known yet | to investigate |

## GECK behaviors geckcmp reproduces

- Variable indices and the reference list are kept from the record being replaced (they encode
  edit history; save games depend on variable indices). New variables get the next index after
  the highest ever used; new references are appended. Unused references are kept.
- `||` binds tighter than `&&`.
- Unary minus, even on a literal, is the operand followed by `~`.
- A repeated variable declaration writes the variable again with the same index.
- A `ref` declaration inside a block counts as a statement for `if` jump counts; `short`, `long`
  and `float` declarations do not.
- Unbalanced `elseif`/`else`/`endif` compile: with no open `if`, there is nothing to patch.
- Arguments to commands that take no parameters are ignored.
- Lines made only of punctuation (e.g. `------`) are ignored.
- SLSD holds only two real fields, the variable index (bytes 0..4) and the type flag (byte 16).
  The GECK fills the rest with uninitialized memory (a heap pointer at 4..8, string fragments at
  17..24); geckcmp writes zeros there and compares only the real fields.
