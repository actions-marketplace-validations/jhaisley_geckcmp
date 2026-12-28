# Known differences

`geckcmp verify FalloutNV.esm`: **2,575 of 2,576** vanilla scripts compile byte-identical to the
GECK (bytecode, variables, references and header). The one left can't be reproduced from the data:

| Script | Cause |
|---|---|
| GomorrahHotelDoorScript | Stale record. It reads `GomorrahCasinoEnterTriggerREF.Follower1` and `.Follower2`, but that reference's script (GomorrahCasinoEnterTriggerScript) no longer declares them: its variables are now Companion1REF and Companion2REF at indices 3 and 4, and its header records 4 as the last index ever used, so indices 1 and 2 were deleted. The stored bytecode reads float variables 1 and 2, compiled before the rename. The GECK would reject this source today too, and the variable names are not stored anywhere, so geckcmp reports a compile error rather than guessing. |

Fixed since the first release: `GetPCMiscStat "Times Addicted"` (misc-stat names, extracted from
Geck.exe), a bare expression after a command that takes no parameters, a line of backticks, and
the `player`/`PlayerREF` duplicate in VHDKimballSpeechSCRIPT (see below).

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
- Anything after a command that takes no parameters is ignored, even an expression
  (`getfurnituremarkerid == 26`).
- Lines made only of punctuation (e.g. `------` or ``` `` ```) are ignored.
- The reference list can hold the player twice, once for the `player` keyword and once for the
  `PlayerREF` editor ID. `player` takes the first matching entry; `PlayerREF` takes the last.
  Otherwise a duplicated form takes the first match, except a bare form in an expression (`Z`,
  or NVSE `R`), which takes the last.
- Misc-stat parameters (`GetPCMiscStat "Times Addicted"`) are the stat's index as a u16.
- SLSD holds only two real fields, the variable index (bytes 0..4) and the type flag (byte 16).
  The GECK fills the rest with uninitialized memory (a heap pointer at 4..8, string fragments at
  17..24); geckcmp writes zeros there and compares only the real fields.
