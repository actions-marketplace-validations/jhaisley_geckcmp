# Mod tests

`geckcmp verify` compiles every script's stored source and compares the result with the
bytecode, variables, references and header the plugin holds (see
[known-differences.md](known-differences.md) for how matching works). Mods compiled by the GECK
with xNVSE are a real-world test of the xNVSE syntax beyond the vanilla masters.

**Mods tested:** 35 plugins with scripts, on 2026-12-29 with geckcmp HEAD. 5,677 of 5,719
scripts identical (99.3%).

| Mod (folder) | Plugin | Identical | Main reasons for the rest |
|---|---|---|---|
| Advanced Recon - Main File 1 - TECH | Advanced Recon Tech.esm | 60 / 60 |  |
| Agua Fria | AguaFria.esm | 41 / 41 |  |
| Bad Touch NVSE | Bad Touch.esm | 4 / 4 |  |
| Beam Rifle Sniper Orange | Beam Rifle Sniper.esp | 1 / 1 |  |
| Better Brotherhood | Better Brotherhood.esm | 19 / 19 |  |
| Better Character Creation | Better Character Creation.esm | 4 / 4 |  |
| Cheat Terminal | FalloutNVCheatTerminal.esp | 7 / 7 |  |
| Christine Follower | ChristineFollower.esp | 4 / 5 | unknown object (1) |
| ChristineSniperStart | ChristineSniperStart.esp | 1 / 1 |  |
| Climate Control - 3D Rain | CC - 3D Rain.esp | 1 / 1 |  |
| Climate Control - Rain | CC - Rain.esp | 2 / 2 |  |
| DYNAVISION 3 | DYNAVISION 3.esm | 22 / 23 | unknown object (1) |
| Enhanced Movement | Enhanced Movement.esp | 39 / 39 |  |
| Essential DLC Enhancements Merged | DLC Enhancements.esp | 18 / 19 | unknown object (1) |
| Fixed ESMs | DeadMoney.esm | 346 / 347 | unknown object (1) |
| Fixed ESMs | FalloutNV.esm | 2580 / 2581 | reads a variable its target no longer has (1) |
| Fixed ESMs | GunRunnersArsenal.esm | 28 / 28 |  |
| Fixed ESMs | HonestHearts.esm | 236 / 239 | unknown object (2); bytecode differs (1) |
| Fixed ESMs | LonesomeRoad.esm | 240 / 242 | unknown object (1); bytecode differs (1) |
| Fixed ESMs | OldWorldBlues.esm | 274 / 278 | unknown object (3); bytecode differs (1) |
| Goodies | ExtraGoodies.esp | 53 / 53 |  |
| Goodies | Goodies.esp | 90 / 109 | bytecode differs (17); reads a variable its target no longer has (1); unknown object (1) |
| JIP Companions Command and Control | JIP Companions Command & Control.esp | 19 / 20 | unknown command (1) |
| Just Assorted Mods | JustAssortedMods.esp | 50 / 52 | `.` after let (1); unknown name (1) |
| ML Utilities Checker | ML Utilities Checker.esm | 1 / 1 |  |
| Return to Sierra Madre | return_deadmoney.esp | 1 / 1 |  |
| Speculatores Augusti | SpeculatoresAugusti.esp | 41 / 41 |  |
| Sunshine on my Shoulders | Sunshine On My Shoulders.esm | 3 / 3 |  |
| The Living Desert - Main File | TLD_Travelers.esm | 53 / 53 |  |
| The Mod Configuration Menu | The Mod Configuration Menu.esp | 5 / 5 |  |
| Unofficial Patch NVSE Plus | Unofficial Patch NVSE Plus.esp | 70 / 70 |  |
| Vanessa | VanessaFollowerNV.esm | 307 / 308 | unknown object (1) |
| Vanilla UI Plus (New Vegas) | Vanilla UI Plus.esp | 7 / 7 |  |
| YUP - Base Game and All DLC | YUP - Base Game + All DLC.esm | 923 / 924 | header differs (1) |
| YUPDate | YUPDate.esm | 127 / 131 | bytecode differs (4) |

"Fixed ESMs" are VNV's patched copies of the vanilla masters, so their counts differ slightly
from the Steam masters in known-differences.md.

## What the failures are

What is left can't be reproduced from the plugins as they are now:

- **bytecode differs:** stale records. Each one reads another script's variable by an index
  that script no longer uses: GoodiesBennyAmbushUDF reads `GoodiesQUEST.iBennyDone` as
  variable 84, which is now 30, and four YUPDate scripts read `YUPDateQUEST.iLRGMST` and
  `iDMGMST` as variables 15 and 16, which are now 29 and 30. The Fixed ESMs' differences are
  the ones known-differences.md lists for the Steam masters.
- **unknown object, or reads a variable its target no longer has:** stale too: a name no record
  has now (renamed or deleted since the script was compiled), or a typo (`VStripMark53'` in
  Goodies). The Fixed ESMs also drop a duplicate record the GECK had
  (`FadeToBlackAndBackQuickHalfsISFX` in HonestHearts.esm).
- **unknown command, unknown name, `.` after let:** stale too: commands their plugins have since
  retired, so no current plugin registers them and the GECK would reject these scripts today.
  JIP LN added `ClearModNVSEVars` in version 41.00 and later removed it (57.30 leaves its opcode,
  0x275D, empty); JIP Companions Command and Control still calls it. `ySIGetTagTrait` came from
  the standalone ySI plugin, which yUI replaced without it; Just Assorted Mods calls it.
- **header differs:** YUP's NiptonSurvivorDeathScript02 header says its last variable is 6,
  but its highest variable is 8. The GECK never writes that; another tool saved the record.

## Embedded scripts

`verify --embedded` checks the scripts stored inside other records instead: terminal menu-item
results (TERM), dialogue results (INFO), quest-stage results (QUST) and package results (PACK).
Each has its own source text, bytecode and references, like a script record. 23 of the plugins
have some: 17,906 of 17,956 identical (99.7%). On the Steam masters, FalloutNV.esm gives
8,832 of 8,835.

| Mod (folder) | Plugin | Identical | Main reasons for the rest |
|---|---|---|---|
| Agua Fria | AguaFria.esm | 5 / 5 |  |
| Better Brotherhood | Better Brotherhood.esm | 39 / 39 |  |
| Better Character Creation | Better Character Creation.esm | 42 / 42 |  |
| Cheat Terminal | FalloutNVCheatTerminal.esp | 2741 / 2750 | unknown object (7); wrong object type (2) |
| Christine Follower | ChristineFollower.esp | 29 / 38 | unknown object (9) |
| DYNAVISION 3 | DYNAVISION 3.esm | 6 / 6 |  |
| Essential DLC Enhancements Merged | DLC Enhancements.esp | 9 / 9 |  |
| Fixed ESMs | DeadMoney.esm | 935 / 945 | bytecode differs (8); unknown object (2) |
| Fixed ESMs | FalloutNV.esm | 8832 / 8835 | unknown object (3) |
| Fixed ESMs | GunRunnersArsenal.esm | 18 / 18 |  |
| Fixed ESMs | HonestHearts.esm | 537 / 537 |  |
| Fixed ESMs | LonesomeRoad.esm | 241 / 242 | bytecode differs (1) |
| Fixed ESMs | OldWorldBlues.esm | 528 / 529 | unknown object (1) |
| Goodies | ExtraGoodies.esp | 48 / 48 |  |
| Goodies | Goodies.esp | 310 / 324 | bytecode differs (11); unknown object (2); reads a variable its target no longer has (1) |
| JIP Companions Command and Control | JIP Companions Command & Control.esp | 12 / 12 |  |
| Speculatores Augusti | SpeculatoresAugusti.esp | 75 / 75 |  |
| The Living Desert - Main File | TLD_Travelers.esm | 14 / 14 |  |
| The Mod Configuration Menu | The Mod Configuration Menu.esp | 5 / 5 |  |
| Unofficial Patch NVSE Plus | Unofficial Patch NVSE Plus.esp | 1 / 1 |  |
| Vanessa | VanessaFollowerNV.esm | 541 / 541 |  |
| YUP - Base Game and All DLC | YUP - Base Game + All DLC.esm | 2831 / 2834 | unknown object (1); bytecode differs (1); header differs (1) |
| YUPDate | YUPDate.esm | 107 / 107 |  |

What is left is mostly stale, as with the script records:

- **unknown object:** a name no record has now. The Cheat Terminal's sources name records that
  have since been renamed (`aaCTPsychoRifle` is now `aaCTPsychoRilfe`) or removed
  (`OutfitPrewarSpring2Dirty1`, `03SinkUpgradeAutoDocCosmetic`), or were edited after
  compiling (`player.removeperk The Professional`, and the `Perk1` template, whose bytecode
  holds a real perk). Christine Follower's `QDeanREF` and Dead Money's
  `NVDLC01DeanPlayerChairRef` are gone too.
- **bytecode differs:** the variable a result reads has changed since. Dead Money's
  `NVDLC01RadioDeanQuest.iAct1b` and the others are floats now, shorts when the dialogue was
  compiled; Goodies' terminals read quest variables at indices the quest no longer uses.
- **wrong object type:** the Cheat Terminal's `player.additem 0100e5ee 1` and `0101029f` (in
  aaSpecialItems) were written when the plugin had one master, so 01 was the plugin itself.
  It now has ten (the DLCs and pre-order packs), the bytecode was renumbered to 0A00E5EE, and
  the text still says 01, which is now Dead Money's: a placed reference (REFR) and a placed
  creature (ACRE), neither of which AddItem takes. geckcmp refuses them, as the GECK would.
- **YUP's hand edits:** two dialogue results YUP changed outside the GECK. One gained
  `RewardXP 45` and its bytecode, but its header still says the script is empty (header
  differs). In Veronica's dismissal result, the reference-list entry for
  `VeronicaHomeMarkerREF` (0x000E683A) was pointed at another reference (0x000E7376) without
  changing the text (bytecode differs).

## Mods outside VNV

Chosen for heavy xNVSE scripting rather than size, and tested on 2026-12-30 with geckcmp HEAD
and tables extracted with xNVSE 6.4.9, JIP LN 57.30, JohnnyGuitar 5.28, ShowOff 1.84 and ITR NVSE
2.3.1 loaded. The VNV results above are the same with these tables as with the older ones.

| Mod | Plugin | Identical | Main reasons for the rest |
|---|---|---|---|
| [Mojave Arsenal](https://www.nexusmods.com/newvegas/mods/62941) 3.3.3 | Mojave Arsenal.esp | 20 / 20 |  |
| [The Frontier](https://www.nexusmods.com/newvegas/mods/68009) 0.7 | The Frontier.esm | 2744 / 2761 standalone, 10181 / 10195 embedded | records not recompiled after their source or the forms they name changed, scripts the GECK refused (no bytecode), one command from The Frontier's own xNVSE plugin |

Mojave Arsenal has no embedded scripts. Its scripts were compiled with different xNVSE versions:
MoArsenalQuestSCRIPT calls xNVSE's own `ar_Cat` (0x167E, added in 6.4.6), and
MoArsenalFnLootAddxNVSEOptimised, compiled earlier, calls JIP LN's (0x22C0), which xNVSE 6.4.6
renamed `JIP_ar_Cat`. With tables from xNVSE 6.4.5 it was 19 / 20. Testing it found two geckcmp
bugs, now fixed (see "Fixed while testing": array parameters in a `Begin Function` header, and
commands xNVSE renamed for JIP).

The Frontier is the largest: one master with 2,761 script records and 10,195 embedded scripts.
It started at 2719 / 2761 and 10179 / 10195. The fixes it led to are all GECK leniencies that its
scripts rely on (see "Fixed while testing"). Of the 17 standalone scripts left:

- 8 name a form the plugin no longer has, or a reference that is no longer persistent: their
  source was edited after the last compile.
- 4 have a record that doesn't match its own source: two with a variable removed (the header
  lists one fewer), `fSin x 1` compiled when JIP's `fSin` took a second argument, and
  `Begin OnActivate (Player)`, compiled with no argument.
- 1 has no bytecode at all (TFunrestraintriggerscript).
- 2 call `TFEnclaveCosmicJetpackQuest`, which isn't in the plugin, and 1 calls
  `GetIsFrontierSteamVersion`, from The Frontier's own plugin DLL, which isn't in the tables.
- 1 is `SetRefName &PCName;'s Items`, which the GECK compiled with no argument. One example
  isn't enough to say what its parser does with `&`.

The 14 embedded scripts left are the same kinds: names of forms that are gone, and result scripts
the GECK refused to compile (`TFLegionQuest5.SetObjectiveCompleted`, a function called on a
quest), stored with no bytecode.

Not testable this way: [Auto-Pickup](https://www.nexusmods.com/newvegas/mods/85813) is a JIP LN
script-runner text file (`nvse/plugins/scripts/ln_*.txt`) that JIP compiles when the game
starts, so there is no plugin and no GECK bytecode to compare with.

## xNVSE plugins in the tables

The tables come from a running GECK (`extract --live`), so a plugin's commands are supported once
it is installed when the tables are extracted. Each plugin below was checked against its
published source with the scripts in `tools/` (see the README) for each command's opcode, name,
short name, parameter types and optional flags.

| Plugin | Version | Opcodes | Commands | Check | Result |
|---|---|---|---|---|---|
| xNVSE | 6.4.9 | 0x1400.. | 634 | `tools/nvsecmp.py` | no differences |
| JIP LN NVSE | 57.30 | 0x2200..0x2942 | 1,118 | `tools/jipcmp.py` | 15, all from other plugins changing JIP's commands (see the README) |
| JohnnyGuitar NVSE | 5.28 | 0x3100..0x3276 | 375 | `tools/jgcmp.py` | no differences |
| ShowOff xNVSE | 1.84 | 0x3C93..0x3D69 | 215 | `tools/jgcmp.py --main SHOWOFF-NVSE/ShowOffNVSE.cpp` | every opcode and name; 22 parameter lists not read |
| [ITR NVSE](https://www.nexusmods.com/newvegas/mods/96922) | 2.3.1 | 0x4008..0x410E | 133 | `tools/jgcmp.py --main itr-nvse/main.cpp` | no differences |

ITR NVSE has no GECK-compiled mod in the test set yet, so its commands are checked against the
source but not yet against GECK bytecode. A synthetic script using eight of them (`Sv_TrimStr`,
`Sv_Join`, `GetRefsSortedByDistance`, `SetFallDamageMult`, `GetDistanceToGround`,
`IsRadioPlaying`, `DisableKeyEx`, `FakeHit`) compiles, and each comes out at ITR's opcode.

## Fixed while testing

- Source text ends at a NUL (many tools store SCTX with a terminator).
- A master's own masters that the plugin doesn't list (YUP and NVMIM patches) no longer stop it
  loading.
- `x = expr` without `let` compiles as `let x := expr`.
- Local variable order is ignored: xEdit saves variables sorted by index, the GECK in
  declaration order, and the game finds them by index.
- `Continue` and `Break` in `while` and `foreach` loops.
- A comma after the function in `Call` (`Call Fn, 20, 20`).
- xNVSE double parameters (type 0x2C), written like a float. JIP's `AuxVarSetFlt` takes one;
  a number there was read as an object name.
- The pre-order packs load alongside a plugin's masters. They add records to FalloutNV.esm's
  FormID space without being masters (`VPreorderCaravan` in CaravanPack.esm), and the GECK has
  them loaded. `--load` adds other files the same way; `--no-packs` turns the packs off.
- Declarations inside `let` and `foreach` (`Let Array_Var aWitnesses := ...`) and with an
  assignment (`ref rSelf = this`, one `let` statement).
- Each variable's stored type byte: 1 for int/short/long/string_var and 0 for the rest from a
  classic declaration, xNVSE's type (array 3, ref 4) from a newer one. Which one depends on the
  xNVSE version, so an existing variable keeps its stored byte, as it keeps its index.
- Commas between a call's arguments inside a vanilla expression
  (`if (ListGetFormIndex List, rForm > -1)`), and `=` as assignment inside an xNVSE expression
  (`if eval (iCount = player.GetItemCount X) > 0`).
- A parenthesized string argument to an xNVSE command is an inline expression, like any other
  parameter (`SetUIStringEx ("..." + x) ...`); it was compiled as literal text.
- The local array list at the end of a `Begin Function` header. Newer xNVSE versions list the
  script's array variables there, older ones list none, so a record keeps what its header has.
  That includes an array parameter, which some versions list too (Mojave Arsenal's
  MoArsenalEvPWBLootEdit); geckcmp used to drop it.
- `%q` in xNVSE format strings becomes a quote, as `%r` becomes a newline.
- When two plugins register a command of the same name (`SetLinkedRef`), the later one wins,
  unless a record's bytecode has the earlier one's opcode and not the later's (The Frontier's
  TFFlyVertibirdQuestScript).
- GECK leniencies The Frontier's scripts rely on, each compiled as the GECK does with a warning:
  - `if a == 1 && && b == 1` (15 scripts): the GECK converts an expression to postfix with an
    operator stack and never checks for operands, so the extra `&&` is written where the stack
    puts it.
  - `if a == 1, b == 1`: the comma stays in the number's token (` 1,`).
  - `--60` is written `~ 60 ~`, the first minus popped by the second.
  - `GetAngle zang` is `GetAngle Z`: an axis is read from its first letter.
  - `Begin OnTriggerEnter RefA RefB`: arguments past a vanilla command's last parameter are
    ignored.
  - `let ref.PlaceAtMe Thing 1`, with no assignment: older xNVSE compiled the bare
    expression. xNVSE 6.4.9 refuses it, so geckcmp accepts it only in a record that already has
    bytecode.
- A form held twice in the reference list is chosen separately in xNVSE expressions and in
  vanilla code: xNVSE's parser adds references under labels of its own (TFLetterThing uses the
  player's first entry in `Begin OnTriggerEnter player` and its second in
  `let s := player.GetName`).
- More argument forms inside expressions: a quest variable (`IsKeyPressed EMLean.iLeanLeftKey`),
  a negative number after a comma (`GetFirstRef 43, -1`), a parenthesized expression for any
  command, a comma after the command (`ListGetNthForm, List, iPos`), and an assignment as
  `eval`'s argument (`eval iTemp = iTemp * 2`).
- `$sVar` as an argument (`SetName $sText rForm`, `EditorIDToFormID $sWeapon`), written as
  the text `$sText`; and `0x1059` and `0b100` as numbers in xNVSE expressions.
- A variable's letter in vanilla code (`f` or `s`) follows its stored type byte: `s` for
  string variables and newer declarations as well as integers.
- An arrow function's body is a whole expression, an assignment included
  (`({} => EMSprint.iSprintJumping = 1)`).
- `foreach (array_var a <- b)`: parentheses around the whole loop expression.
- An EditorID that several files define (three DLCs each have a
  `FadeToBlackAndBackQuickHalfsISFX`) resolves to the form the record already references.
- Output-variable parameters (type 0x2D, xNVSE's `WorldToScreen`): the variable itself.
- Typed parameters in a function header (`Begin Function {ref rActor, int iCount}`) declare
  the ones not declared yet.
- A FormID written in hex as an object argument, any number of digits, when a record has it
  (`player.AddItem 4240 1000`, `AddPerk 3131`). Elsewhere a bare FormID still needs 6 to 8
  digits, so a short number stays a number.
- A placed reference for an actor-base parameter stands for its base object
  (`SetEssential CraigBooneREF 1` references Boone's NPC record, not the reference).
- A `*` where an argument would start ends a command's arguments, and the rest of the line is
  dropped (`ApplyImageSpaceModifier VCG01FadeInFromBlackISFX *` in VCG01's first stage,
  `player.additem caps001 200 * VFreeformMcCarran.iMetalTotal`).
- A quoted EditorID before a `.` is the form, like a quoted FormID (`"1EKeithREF".Disable` in
  YUP).
- A `.` with no reference before it (`.evp`, a line of its own in Vanessa's dialogue): the
  GECK writes the command alone.
- FormIDs written in hex: bare with 6 to 8 digits (`... 0010AF14`), or quoted with any number
  of digits before a `.` or as an expression operand (`"127EAC".Disable`,
  `set rForm to "00107811"`).
- Lambdas: `{params} => expr` and an inline `(begin function {params} ... end)`, which can
  span several lines. Each compiles to a nested script inside the expression.
- A variable declared again inside a lambda (YUPDateMasterSCRIPT's `float fValue`) gets a new
  index of its own, as newer xNVSE versions do; the code still reads the first one.
- `%r` and `%q` in a string inside an xNVSE expression (`let s := "Hack " + $r + "%r(Science"`),
  as in a command's format string.
- A plugin command called without arguments whose optional parameters changed between versions
  (`GetReticleRange`, `GetItemRefCurrentHealth`, `GetGlobalTimeMultiplier`): the record's
  bytecode shows whether it wrote an argument count, and the compile keeps that.
- A comma after an arrow function's body (`({} => a > 0, b > 2)`): xNVSE ends the body at the
  comma and drops the rest, so the function only checks `a > 0`.
- A comma after a parenthesized argument
  (`(Sv_Construct (GetFormDescription M) (GetValueAlt A), (GetValueAlt B))`): xNVSE ends the
  arguments there and drops the rest, up to the closing parenthesis.
- An operand right after another in a vanilla expression, with no operator between: a number
  after a command's last argument (`if GetWeaponItemMod 2 W 2 == M`) or a missing `+`
  (`Set Timer to Timer GetSecondsPassed`). The GECK writes it as one more operand.
- `set` with a reference prefix (`VanessaSidneyREF.Set VanessaSidneyREF.x to 0`): the GECK
  writes the prefix, then the `set`.
- `$(expr)` as a command's argument (`GetNifBlockTranslation $(JBT.sBodyPart) 1`): the GECK
  takes the `$` as a one-character argument and the parentheses as the next one.
- `let` inside an expression (`eval x > 1 && (let s += "+")`), a call to `let` with the same
  arguments as the statement.
- `_` blocks (`Begin _Function`, `Begin _MenuMode 1003`), xNVSE's compiler override: the block
  starts with `@PushExecutionContext` and ends with `@PopExecutionContext`, and every command's
  arguments are xNVSE expressions (marked FFFF, or FEFF for the block's own), so `GetAV iAV`
  can take an actor value from a variable.
- A number for xNVSE's any-form parameter is a FormID in hex (`GetPerkModifier 56 0 player 1`).
- Commands xNVSE has since replaced (`CallAfterSeconds` was 0x1622 and is kept as
  `CallAfterSeconds_OLD`): a record whose bytecode has the old opcode, and not the new one, gets
  the old command.
- A JIP LN command xNVSE later took the name of (`ar_Cat`, renamed `JIP_ar_Cat` in xNVSE 6.4.6):
  a record whose bytecode has JIP's opcode, and not xNVSE's, gets JIP's, as with `_OLD`
  (Mojave Arsenal, Unofficial Patch NVSE Plus).
- A form of the wrong type for a command's parameter is an error, as in the GECK
  (`SetEssential TestItem 1`: a MISC is not an actor base); geckcmp used to write it anyway,
  and the script then misbehaved in game. Only the GECK's own parser checks this, so plugin
  commands parsed by xNVSE, ref variables and parameter types whose rule isn't clear accept any
  form.

## Running it

```powershell
geckcmp verify "<mods>\<Mod>\<Plugin>.esp" --data "<game>\Data" --data "<mods>\<Master's mod>"
```

Pass a `--data` folder for every mod that holds one of the plugin's masters. The pre-order packs
are loaded from the game's Data folder when found.
