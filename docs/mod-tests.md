# Mod tests

`geckcmp verify` compiles every script's stored source and compares the result with the
bytecode, variables, references and header the plugin holds (see
[known-differences.md](known-differences.md) for how matching works). Mods compiled by the GECK
with xNVSE are a real-world test of the xNVSE syntax beyond the vanilla masters.

**Mods tested:** 35 plugins with scripts, on 2026-12-28 with geckcmp HEAD. 5,671 of 5,713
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
| Speculatores Augusti | SpeculatoresAugusti.esp | 35 / 35 |  |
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
- **unknown command, unknown name, `.` after let:** commands from xNVSE plugins that aren't in
  the extracted tables (`ClearModNVSEVars`, ySI's `ySIGetTagTrait`). With the plugin installed,
  `geckcmp extract --live` would add them.
- **header differs:** YUP's NiptonSurvivorDeathScript02 header says its last variable is 6,
  but its highest variable is 8. The GECK never writes that; another tool saved the record.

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
- `%q` in xNVSE format strings becomes a quote, as `%r` becomes a newline.
- When two plugins register a command of the same name (`SetLinkedRef`), the later one wins.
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

## Running it

```powershell
geckcmp verify "<mods>\<Mod>\<Plugin>.esp" --data "<game>\Data" --data "<mods>\<Master's mod>"
```

Pass a `--data` folder for every mod that holds one of the plugin's masters. The pre-order packs
are loaded from the game's Data folder when found.
