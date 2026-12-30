# Known differences

`geckcmp verify` compiles every script's stored source and compares the result with the GECK's
stored bytecode, variables, references and header:

| Master | Identical |
|---|---|
| FalloutNV.esm | 2,575 / 2,576 |
| DeadMoney.esm | 346 / 347 |
| HonestHearts.esm | 237 / 239 |
| OldWorldBlues.esm | 276 / 278 |
| LonesomeRoad.esm | 241 / 242 |
| GunRunnersArsenal.esm | 28 / 28 |

The 7 left are stale records: the stored bytecode was not compiled from the stored source as the
game data stands now. The GECK would not reproduce them either, so geckcmp does not try (a
guess would be the only way). In the shipped game several of them misbehave for the same reason.

| Master | Script | Why it can't be reproduced |
|---|---|---|
| FalloutNV.esm | GomorrahHotelDoorScript | Reads `GomorrahCasinoEnterTriggerREF.Follower1` and `.Follower2`. That reference's script (GomorrahCasinoEnterTriggerScript) no longer declares them: its variables are now Companion1REF and Companion2REF at indices 3 and 4, and its header records 4 as the last index ever used, so indices 1 and 2 were deleted. The bytecode reads float variables 1 and 2 from before the rename. The GECK would reject the source today. |
| DeadMoney.esm | NVDLC01HoloCasinoCodeHolderSCRIPT | Line 95 names `HologramStopPackage`; no record has that editor ID (the package is `NVDLC01HologramStopPackage`). The GECK would reject the source. |
| HonestHearts.esm | NVDLC02MQ05CodeHolderSCRIPT | Line 23 names `NVDLC02SorrowMQ05REF`, which no longer exists, and the source was edited after the last compile: the bytecode still has an `if (Player.GetDistance ...)` that the source now comments out. |
| HonestHearts.esm | NVDLC02JoshuaGrahamLeaveForceGreetTriggerSCRIPTDUPLICATE000 | A duplicated record. Its source names `NVDLC02JoshuaGrahamLeaveForceGreetPACKAGE` (0100F8C5), but its bytecode uses the copy made with it, `...PACKAGEDUPLICATE000` (0100F903): duplication remapped the references without recompiling the source. |
| OldWorldBlues.esm | NVDLC03SinkNukaColaMachineSCRIPT | `ShowMessage NVDLC03SinkNukaColaMachineMsg`: the message was renamed to `NVDLC03HQNukaColaMachineMsg` after the last compile (the reference list holds it). The GECK would reject the source. |
| OldWorldBlues.esm | NVDLC03StealthSuitISFXSCRIPT | Compiled by an older GECK. Its `GetInCharGen` is opcode 0x127C; in the final Geck.exe (and the game) `GetInCharGen` is 0x127F and 0x127C is `PrintTrackedCells`, so the shipped script calls the wrong command. |
| LonesomeRoad.esm | NVDLC04TunnelDeathclawRushTriggerSCRIPT | Sets `...REF.bRetreat` on six tunnelers as variable 8. NVDLC04TunnelerSCRIPT was edited after this script was last compiled: `bRetreat` is now 9 and 8 is `fTimer`, so the shipped script sets the wrong variable. |

Fixed since the first release: misc-stat names (`GetPCMiscStat "Times Addicted"`), a bare
expression after a command that takes no parameters, a line of backticks, a colon used as an
argument separator, and duplicated `player`/`PlayerREF` references (see below).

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
- The reference list can hold a form twice. In memory the GECK labels each entry with the spelling
  that created it (`player` and `PlayerREF` both name the player) and looks names up by label,
  so the same form can resolve to different entries in one script, in either order. Labels are
  not saved. geckcmp recovers them from the record's existing bytecode: of the possible
  spelling-to-entry choices it takes the one that reproduces that code, or for an edited script
  the one that keeps the most statements unchanged. With no existing code it uses a fixed rule:
  the first match, or the last for a bare form in an expression (`Z`, or NVSE `R`) and for
  `PlayerREF`.
- A colon between arguments is a separator, like a comma (`ShowMessage SomeMSG:`).
- Misc-stat parameters (`GetPCMiscStat "Times Addicted"`) are the stat's index as a u16.
- SLSD holds only two real fields, the variable index (bytes 0..4) and the type flag (byte 16).
  The GECK fills the rest with uninitialized memory (a heap pointer at 4..8, string fragments at
  17..24); geckcmp writes zeros there and compares only the real fields.

## Checks for new scripts

geckcmp refuses what the GECK refuses, so a new script doesn't compile into broken bytecode.
Each check was run against every GECK-compiled script in the masters and a large mod list
(`geckcmp verify`), and relaxed wherever a shipped script showed the GECK accepts more.

- A script record starts with `scn`/`scriptname`, has only one, and keeps every command inside
  a Begin block (declarations may stand outside one). Result scripts (dialogue, quest stage,
  terminal menu item) have neither.
- A Begin block is closed by `End` before the next starts (no nesting), and by the end of the
  script. An `if` is closed by `endif` before its block's `End`, and before the `loop` of a
  `while`/`foreach` it is inside; a `while`/`foreach` is closed by `loop`.
- A command or Begin block gets an argument for each required parameter. They are counted, not
  matched by position: a format string's optional variables come before `sv_Count`'s required
  string variable.
- A command can't be called on a quest or on a number variable, and a number variable can't
  stand for an object argument.
- A placed reference named by its EditorID in a script record is persistent.
- An axis parameter starts with `X`, `Y` or `Z` (the GECK reads only the first letter, so
  `zang` is Z); ShowMessage's display time is an integer; a number
  parameter takes a number, a variable or a global, not another kind of form.
- `let` (and `x = ...`) assigns to a variable, a global, `Quest.var`/`ref.var` or an array
  element; `let x == 5` is refused, as xNVSE 6.4.9 refuses it. A record an older xNVSE
  compiled with no assignment is still recompiled, with a warning.
- A string is closed by its quote on the same line; a quoted `"("` is text, not a parenthesis.
- A variable can't be declared again with another type (a lambda's own declaration can).
- Expressions nest at most 256 levels deep.

What the GECK accepts, and shipped scripts use, still compiles: a stray `endif` or `else`, an
`else` or `elseif` after an `else` (VCassTimerRegionBarkScript, Lucky38MrHouseTerminalCodeSCRIPT),
an argument to a Begin block that takes none (`BEGIN ScriptEffectStart EnchARCHIMEDESEffect`), a
command called on a base object (`Lucky38Faction.GetFactionRelation Player`), and a
non-persistent reference in a result script or written as a quoted FormID
(`"171B39".AddItemAlt`).

Some of it is almost certainly a mistake in new source, though. Compiling from a `.gek` file,
`geckcmp compile` prints a warning for each (`warning: <EditorID>: line N: ...`) and compiles
it as the GECK does:

- a `*` where an argument would start, which ends the arguments;
- an operand right after another with no operator between (`set x to x 2`);
- a comma ending an arrow function's body or a parenthesized call's arguments, which drops the
  rest up to the `)`;
- `.Cmd` with no reference before the `.`;
- a short hex name read as a FormID (`AddItem f 1` is Caps001, `MoveTo 14` the player);
- arguments to a Begin block that takes none, and arguments past a vanilla command's last
  parameter;
- an operator where an operand belongs (`a && && b`), and two minus signs in a row (`--60`);
- a comma right after a number in an expression (`if a == 1, b == 1`), kept in the number;
- an axis longer than one letter (`GetAngle zang`).

## Accepted where the GECK refuses

`ForEachAlt aSource vValue [vKey]` (xNVSE) compiles in geckcmp, with an info line
(`info: <EditorID>: line N: ...`) for `.gek` sources, though the GECK refuses it. Before the
GECK, or xNVSE at runtime (Hot Reload, `CompileScript`), compiles a GECK-syntax script, xNVSE's
preprocessor checks its loop structure against a list of loop keywords that has `while` and
`foreach` but not `ForEachAlt`, so it rejects the `loop` that closes one ("Invalid loop
structure"). Only xNVSE's newer compiler (`name X;` scripts) writes ForEachAlt. The bytecode is
an ordinary xNVSE loop that the game runs: over 50,000 elements on xNVSE 6.4.5 it took 4 ms
where `foreach` took 27 (a list array) and 6 ms where it took 30 (a map). A script that uses it
can then only be compiled with geckcmp. Its elements must share one type: one that doesn't
match the value variable stops the loop with an error.
