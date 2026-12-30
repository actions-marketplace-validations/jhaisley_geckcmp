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

## Script bytecode (SCDA), as observed

All values little-endian. A statement is `opcode u16, length u16, payload`. A command called on a
reference is prefixed with `1C 00, reference index u16`.

- `ScriptName`/`scn`: `1D 00 00 00` (no payload).
- `Begin`: `10 00, len, event u16, block length u32, [parameter count u16, parameters]`. The block
  length covers everything after the Begin header up to and including the matching `End`
  (`11 00 00 00`). Events without parameters have no count.
- `if`/`elseif`: `jump count u16, expression length u16, expression`. The jump count is the number
  of statements to skip when the condition is false. `else`: `17 00 02 00, jump count`.
  `endif` is an explicit statement: `19 00 00 00`. `return`: `1E 00 00 00`.
- `set`: `target, expression length u16, expression`. The target is a variable token
  (`s`/`f` + index), or `r` + reference index then `s`/`f` + index for `Quest.var`.
- Commands: `opcode, length, [argument count u16, arguments]`. A command whose definition has no
  parameters is written with length 0 and no count; one with only optional parameters that were
  omitted still writes a count of 0.

### Expressions (in `set`, `if`, `elseif`)

Postfix order, each token preceded by a space (`0x20`), parentheses removed:
- number literals: the source text as written (`2.0` stays the three characters `2.0`);
- operators: their ASCII text (`==`, `!=`, `&&`, `||`, `<=`, `+`...);
- local variables: `s` (short/long/int) or `f` (float/ref) + variable index u16;
- `Quest.var` / `ref.var`: `r` + reference index, then `s`/`f` + the variable's index in that
  quest's or reference's script;
- functions: `X` + opcode u16 + argument length u16 [+ count + arguments], optionally preceded by
  `r` + reference index for `ref.Function`. Arguments inside are binary, as for commands.

### Command arguments

- strings: length u16 + bytes (no terminator);
- integer parameters: `n` + i32; float parameters: `z` + f64 for a literal;
- variables: `s`/`f` + index; forms (quest, item, actor, faction, sound, message...): `r` +
  reference index; a reference variable is also `r`, through an `SCRV` reference entry;
- enumerations (actor value, animation group, sex, critical stage...): u16 index;
- axis: the character `X`, `Y` or `Z`.
- Some commands have their own compilers (e.g. `ShowMessage` appends 7 bytes for its format
  variables); the command table marks these.

### Variables

Variable indices are not derived from the source alone: the GECK keeps a variable's index across
edits (save games depend on it) and gives new variables the next free index. geckcmp therefore
reuses the indices in the script record it replaces and numbers only new variables.

## xNVSE extensions, as observed

- `let <expr>`: opcode 0x1539, then version byte 1, expression length u16 (counting its own two
  bytes), then xNVSE tokens in postfix order; `:=` is operator 0 (right-associative).
- `while <expr>` (0x153B) / `foreach <expr>` (0x153D): u32 jump target, version 1, sized
  expression. The jump target is the absolute bytecode offset just after the matching `loop`
  (0x153C, no payload). `foreach` uses the `<-` operator (26).
- `ForEachAlt aSource vValue [vKey]` (0x1670): the same u32 jump target, then the arguments
  as any xNVSE command writes them (u8 count, then each sized expression). xNVSE checks that
  the second is a variable and the third a number or string variable. Taken from xNVSE's parser
  (`Cmd_BeginLoop_Parse`, `ExpressionParser::ParseArgs`), not from GECK output: the GECK
  refuses ForEachAlt in GECK-syntax scripts (see known-differences.md), so only xNVSE's newer
  compiler writes it, and no plugin in the test corpora uses it yet.
- `Begin Function {a, b}`: block type 0x0D; after the block length: version 1, parameter count,
  then per parameter its variable index u16 and xNVSE type (0 float, 1 int, 2 string, 3 array,
  4 ref), then a 0 byte (the count of array parameters, always 0 in current xNVSE).
- xNVSE tokens: numbers `B` u8 / `I` u16 / `L` u32 for whole numbers, else `Z` + f64 (negatives
  use the negation operator 20); strings `S` + u16 length + bytes; forms `R` / globals `G` + u16
  reference index; variables `V` + type + u16 reference index (0 = local) + u16 variable index;
  commands `X` + u16 calling reference + u16 opcode + u16 argument length (counting itself) +
  arguments; a command called on the value on the stack (`a.Cmd`) is `x`, followed by operator
  40 (`.`); operators are their one-byte type (`[` is 24, `::` is 36).
- Expression-style arguments (`ar_*`, `eval`, `SetFunctionValue`...): u8 count, then each
  argument as a u16 length (counting itself) + tokens. `call Fn a b`: count 1 + the sized
  function expression, then u8 count + sized arguments.
- Standard arguments to xNVSE-parsed commands use the vanilla format; inside xNVSE expressions
  the u16 argument count is written even when the command has no parameters. A parenthesized
  argument is an inline expression: `FF FF`, then a sized xNVSE expression.
- `%r` in an xNVSE format string compiles to a newline.
- In vanilla `if`/`set` expressions, a command with expression-style arguments (e.g. `eval`)
  still writes them in the xNVSE format.
- xNVSE operator precedence is the conventional one (`&&` above `||`), unlike vanilla.
