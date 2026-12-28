# Mod tests

`geckcmp verify` compiles every script's stored source and compares the result with the
bytecode, variables, references and header the plugin holds (see
[known-differences.md](known-differences.md) for how matching works). Mods compiled by the GECK
with xNVSE are a real-world test of the xNVSE syntax beyond the vanilla masters.

**Mods tested:** 35 plugins with scripts, on 2026-12-28 with geckcmp db1eeaf. 5,567 of 5,713
scripts identical (97.4%).

| Mod (folder) | Plugin | Identical | Main reasons for the rest |
|---|---|---|---|
| Advanced Recon - Main File 1 - TECH | Advanced Recon Tech.esm | 60 / 60 |  |
| Agua Fria | AguaFria.esm | 36 / 41 | missing ) (3); `$` in arguments (2) |
| Bad Touch NVSE | Bad Touch.esm | 3 / 4 | unknown name (1) |
| Beam Rifle Sniper Orange | Beam Rifle Sniper.esp | 1 / 1 |  |
| Better Brotherhood | Better Brotherhood.esm | 17 / 19 | bytecode differs (2) |
| Better Character Creation | Better Character Creation.esm | 3 / 4 | bytecode differs (1) |
| Cheat Terminal | FalloutNVCheatTerminal.esp | 7 / 7 |  |
| Christine Follower | ChristineFollower.esp | 4 / 5 | unknown object (1) |
| ChristineSniperStart | ChristineSniperStart.esp | 1 / 1 |  |
| Climate Control - 3D Rain | CC - 3D Rain.esp | 1 / 1 |  |
| Climate Control - Rain | CC - Rain.esp | 2 / 2 |  |
| DYNAVISION 3 | DYNAVISION 3.esm | 21 / 23 | `.` in expression (1); unknown object (1) |
| Enhanced Movement | Enhanced Movement.esp | 26 / 39 | bytecode differs (5); `.` in expression (4); missing ) (3); `$` after let (1) |
| Essential DLC Enhancements Merged | DLC Enhancements.esp | 17 / 19 | unknown object (1); bytecode differs (1) |
| Fixed ESMs | DeadMoney.esm | 346 / 347 | unknown object (1) |
| Fixed ESMs | FalloutNV.esm | 2580 / 2581 | reads a variable its target no longer has (1) |
| Fixed ESMs | GunRunnersArsenal.esm | 28 / 28 |  |
| Fixed ESMs | HonestHearts.esm | 236 / 239 | unknown object (2); bytecode differs (1) |
| Fixed ESMs | LonesomeRoad.esm | 240 / 242 | unknown object (1); bytecode differs (1) |
| Fixed ESMs | OldWorldBlues.esm | 274 / 278 | unknown object (3); bytecode differs (1) |
| Goodies | ExtraGoodies.esp | 50 / 53 | bytecode differs (3) |
| Goodies | Goodies.esp | 88 / 109 | bytecode differs (17); reads a variable its target no longer has (1); missing ) (1); `2` in expression (1) |
| JIP Companions Command and Control | JIP Companions Command & Control.esp | 14 / 20 | `.` in expression (2); `$` in expression (1); `:=` in expression (1); unknown command (1) |
| Just Assorted Mods | JustAssortedMods.esp | 20 / 52 | bytecode differs (18); unknown name (5); `$` in arguments (3); missing ) (2) |
| ML Utilities Checker | ML Utilities Checker.esm | 0 / 1 | bytecode differs (1) |
| Return to Sierra Madre | return_deadmoney.esp | 1 / 1 |  |
| Speculatores Augusti | SpeculatoresAugusti.esp | 35 / 35 |  |
| Sunshine on my Shoulders | Sunshine On My Shoulders.esm | 3 / 3 |  |
| The Living Desert - Main File | TLD_Travelers.esm | 53 / 53 |  |
| The Mod Configuration Menu | The Mod Configuration Menu.esp | 5 / 5 |  |
| Unofficial Patch NVSE Plus | Unofficial Patch NVSE Plus.esp | 62 / 70 | missing ) (5); `,` after let (1); `,` in expression (1); bytecode differs (1) |
| Vanessa | VanessaFollowerNV.esm | 305 / 308 | `GetSecondsPassed` in expression (1); unknown command (1); unknown object (1) |
| Vanilla UI Plus (New Vegas) | Vanilla UI Plus.esp | 3 / 7 | `$` in expression (1); `$` in arguments (1); unknown block type _Function (1); unknown name (1) |
| YUP - Base Game and All DLC | YUP - Base Game + All DLC.esm | 920 / 924 | bytecode differs (3); header differs (1) |
| YUPDate | YUPDate.esm | 105 / 131 | bytecode differs (24); missing ) (2) |

"Fixed ESMs" are VNV's patched copies of the vanilla masters, so their counts differ slightly
from the Steam masters in known-differences.md.

## What the failures are

- **Newer xNVSE syntax not supported yet:** an assignment inside an
  expression (`if eval (iCount = player.GetItemCount X) > 0`), commas inside a vanilla
  `if (...)` (`if (ListGetFormIndex List, rForm > -1)`) and a comma after an arrow function's
  body (`({} => a > 0, b > 2)`); the last three are reported as "missing )".
- **unknown object:** a name no record has: renamed or deleted since the script was compiled
  (stale records, as in known-differences.md), or a typo (`VStripMark53'` in Goodies).
- **`.` in expression:** a quest variable as a command's argument inside `if`
  (`if IsKeyPressed EMLean.iLeanLeftKey`).
- **bytecode differs:** compiles, but to different bytecode. Not yet investigated; some are
  stale records (GoodiesBennyAmbushUDF reads `GoodiesQUEST.iBennyDone` as variable 84, which is
  now 30).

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
  assignment (`int x = 5`).
- Each variable's stored type byte: 1 for int/short/long/string_var and 0 for the rest from a
  classic declaration, xNVSE's type (array 3, ref 4) from a newer one. Which one depends on the
  xNVSE version, so an existing variable keeps its stored byte, as it keeps its index.
- Typed parameters in a function header (`Begin Function {ref rActor, int iCount}`) declare
  the ones not declared yet.
- FormIDs written in hex: bare with 6 to 8 digits (`... 0010AF14`), or quoted with any number
  of digits before a `.` or as an expression operand (`"127EAC".Disable`,
  `set rForm to "00107811"`).
- Lambdas: `{params} => expr` and an inline `(begin function {params} ... end)`, which can
  span several lines. Each compiles to a nested script inside the expression.

## Running it

```powershell
geckcmp verify "<mods>\<Mod>\<Plugin>.esp" --data "<game>\Data" --data "<mods>\<Master's mod>"
```

Pass a `--data` folder for every mod that holds one of the plugin's masters. The pre-order packs
are loaded from the game's Data folder when found.
