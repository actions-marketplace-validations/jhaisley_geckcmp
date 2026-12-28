# Known differences

`geckcmp verify FalloutNV.esm`: **2,575 of 2,576** vanilla scripts compile byte-identical to the
GECK (bytecode, variables, references and header). The one left can't be reproduced from the data:

| Script | Cause |
|---|---|
| GomorrahHotelDoorScript | Stale record. It reads `GomorrahCasinoEnterTriggerREF.Follower1` and `.Follower2`, but that reference's script (GomorrahCasinoEnterTriggerScript) no longer declares them: its variables are now Companion1REF and Companion2REF at indices 3 and 4, and its header records 4 as the last index ever used, so indices 1 and 2 were deleted. The stored bytecode reads float variables 1 and 2, compiled before the rename. The GECK would reject this source today too, and the variable names are not stored anywhere, so geckcmp reports a compile error rather than guessing. |

Fixed since the first release: `GetPCMiscStat "Times Addicted"` (misc-stat names, extracted from
Geck.exe), a bare expression after a command that takes no parameters, a line of backticks, and
the `player`/`PlayerREF` duplicate in VHDKimballSpeechSCRIPT (see below).

## DLC masters

| Master | Identical |
|---|---|
| DeadMoney.esm | 344 / 347 |
| HonestHearts.esm | 237 / 239 |
| OldWorldBlues.esm | 275 / 278 |
| LonesomeRoad.esm | 241 / 242 |
| GunRunnersArsenal.esm | 28 / 28 |

| Master | Script | Cause | Status |
|---|---|---|---|
| DeadMoney.esm | NVDLC01KitchenGasDamageTriggerSCRIPT | The reference list holds the player twice. `player.` uses the second entry and `PlayerREF.` the first, the opposite of VHDKimballSpeechSCRIPT, so the `PlayerREF`-takes-the-last rule is wrong. The GECK seems to label each entry with the spelling that created it; the labels are not saved. | to do |
| DeadMoney.esm | NVDLC01GlobalToxicDamageSCRIPT | Same as above: `PlayerREF` uses entry 1, `Player` entry 2. | to do |
| DeadMoney.esm | NVDLC01HoloCasinoCodeHolderSCRIPT | Line 95 names `HologramStopPackage`; no record has that editor ID (the package is `NVDLC01HologramStopPackage`). Stale: the GECK would reject the source. | can't reproduce |
| HonestHearts.esm | NVDLC02MQ05CodeHolderSCRIPT | Line 23 names `NVDLC02SorrowMQ05REF`, which no longer exists, and the source was edited after the last compile: the bytecode still has an `if (Player.GetDistance ...)` that the source now comments out. | can't reproduce |
| HonestHearts.esm | NVDLC02JoshuaGrahamLeaveForceGreetTriggerSCRIPTDUPLICATE000 | A duplicated record. Its source names `NVDLC02JoshuaGrahamLeaveForceGreetPACKAGE` (0100F8C5), but its bytecode uses the copy made with it, `...PACKAGEDUPLICATE000` (0100F903): duplication remapped the references without recompiling the source. | can't reproduce |
| OldWorldBlues.esm | NVDLC03SinkMainComputerSCRIPT | `ShowMessage NVDLC03HQBuddyUnlockMSG:`, a colon typed for `;`. | to do |
| OldWorldBlues.esm | NVDLC03SinkNukaColaMachineSCRIPT | `ShowMessage NVDLC03SinkNukaColaMachineMsg`: the message was renamed to `NVDLC03HQNukaColaMachineMsg` after the last compile (the reference list holds it). | can't reproduce |
| OldWorldBlues.esm | NVDLC03StealthSuitISFXSCRIPT | Compiled by an older GECK. Its `GetInCharGen` is opcode 0x127C; in the final Geck.exe (and the game) `GetInCharGen` is 0x127F and 0x127C is `PrintTrackedCells`, so the shipped script calls the wrong command. | can't reproduce |
| LonesomeRoad.esm | NVDLC04TunnelDeathclawRushTriggerSCRIPT | Sets `...REF.bRetreat` on six tunnelers as variable 8. NVDLC04TunnelerSCRIPT was edited after this script was last compiled: `bRetreat` is now 9 and 8 is `fTimer`, so the shipped script sets the wrong variable. | can't reproduce |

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
