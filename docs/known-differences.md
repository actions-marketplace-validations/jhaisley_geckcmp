# Known differences

`geckcmp verify FalloutNV.esm`: **2,570 of 2,576** vanilla scripts compile byte-identical to the
GECK (bytecode, variables, references and header). The remaining six:

| Script | Cause | Status |
|---|---|---|
| CGTutorialSCRIPT, VCGTutorialSCRIPT | `GetPCMiscStat "Times Addicted"`: a quoted misc-stat name, compiled as the stat's index (u16: "Locations Discovered" is 1, "Times Addicted" 10); needs the misc-stat name table from Geck.exe | to do |
| VNelsonHostageRestrain | a bare expression as a statement (`getfurnituremarkerid == 26`): the GECK compiles the command alone, since it takes no parameters | to do |
| VCG04ActivatorScript | a line of backticks, which the GECK ignores | to do |
| GomorrahHotelDoorScript | Stale record. It reads `GomorrahCasinoEnterTriggerREF.Follower1` and `.Follower2`, but that reference's script no longer declares them (its variables are now Companion1REF and Companion2REF at indices 3 and 4; indices 1 and 2 were deleted). The bytecode is from before the rename; the GECK would reject the source today. | can't reproduce |
| VHDKimballSpeechSCRIPT | The reference list holds the player (0x14) twice, at entries 45 and 51. `Player.` calls use entry 45 and `PlayerREF.IsSpellTarget` uses 51: the GECK keeps the spelling apart | to do |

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
