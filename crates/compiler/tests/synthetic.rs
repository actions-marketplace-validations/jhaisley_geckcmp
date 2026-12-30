//! Synthetic tests: made-up commands, forms and opcodes, so nothing from the game is needed.

use geckcmp_compiler::env::{Env, Form, FormKind, FormOrigin};
use geckcmp_compiler::{compile, compile_with, Compiled, Options, Prior, RefEntry, Var};
use geckcmp_tables::{Command, Param, ParseKind};
use std::collections::HashMap;

const PLAYER: u32 = 0x14;
const ITEM: u32 = 0x0100_0800;
const MSG: u32 = 0x0100_0801;
const FUNC: u32 = 0x0100_0802;
/// A quest whose script has `int iKey` at index 3.
const QUEST: u32 = 0x0100_0803;
/// A placed reference whose base object is ITEM.
const PLACED: u32 = 0x0100_0804;
/// A form with a short FormID, as the game's early records have.
const SHORT: u32 = 0x4240;
// Forms with a record type, for parameter type checks (the others have none, so pass any check).
/// A MISC item.
const T_MISC: u32 = 0x0100_0810;
/// An NPC_ base.
const T_NPC: u32 = 0x0100_0811;
/// A placed actor (ACHR) whose base is T_NPC.
const T_ACTOR: u32 = 0x0100_0812;
/// A placed object (REFR) whose base is T_MISC.
const T_MISC_REF: u32 = 0x0100_0813;
/// The player's base object.
const PLAYER_BASE: u32 = 0x7;
/// A quest (QUST).
const T_QUEST: u32 = 0x0100_0814;
/// A placed object (REFR) that isn't persistent.
const T_TEMP_REF: u32 = 0x0100_0815;
/// A global variable (GLOB).
const T_GLOBAL: u32 = 0x0100_0816;

const OP_GIVE: u16 = 0x1200;
const OP_PING: u16 = 0x1201;
const OP_PING_OLD: u16 = 0x1299;
const OP_PING_JIP: u16 = 0x1298;
/// An earlier command named TestPing, which the table's later TestPing replaced.
const OP_PING_SHADOW: u16 = 0x1297;
const OP_STAT: u16 = 0x1202;
const OP_MSG: u16 = 0x1203;
const OP_LOOKUP: u16 = 0x1204;
const OP_SET_DOUBLE: u16 = 0x1205;
const OP_NUM: u16 = 0x1206;
const OP_OUT: u16 = 0x1207;
const OP_ESSENTIAL: u16 = 0x1208;
const OP_SET_ESSENTIAL: u16 = 0x1209;
const OP_ADD_ITEM: u16 = 0x120A;
const OP_ODD: u16 = 0x120B;
const OP_PLUGIN_BASE: u16 = 0x120C;
const OP_EXPR_BASE: u16 = 0x120D;
// xNVSE opcodes, as in its command table
const OP_WHILE: u16 = 0x153B;
const OP_LOOP: u16 = 0x153C;
const OP_CONTINUE: u16 = 0x153E;
const OP_BREAK: u16 = 0x153F;
const OP_FOREACH_ALT: u16 = 0x1670;
const OP_CALL: u16 = 0x1545;
const OP_SET_VALUE: u16 = 0x1546;
/// A command taking a function, like xNVSE's CallWhen or CallAfterSeconds.
const OP_RUN: u16 = 0x1644;

/// A misc-stat parameter (type 0x29), named by a quoted string.
const MISC_STAT: u32 = 0x29;

fn param(type_id: u32) -> Param {
    Param {
        label: String::new(),
        type_id,
        optional: false,
    }
}

fn labeled(type_id: u32, label: &str) -> Param {
    Param {
        label: label.into(),
        ..param(type_id)
    }
}

fn command(name: &str, opcode: u16, params: Vec<Param>, parse: ParseKind) -> Command {
    Command {
        name: name.into(),
        short_name: String::new(),
        opcode: opcode.into(),
        needs_parent: 0,
        params,
        parse_va: 0,
        has_eval: true,
        flags: 0,
        parse,
    }
}

struct Mock {
    commands: HashMap<String, Command>,
    blocks: HashMap<String, Command>,
    forms: HashMap<String, u32>,
    stats: HashMap<String, u16>,
}

impl Mock {
    fn new() -> Self {
        let commands = [
            // an object (any form) and an integer
            command(
                "TestGive",
                OP_GIVE,
                vec![param(0x03), param(0x01)],
                ParseKind::Vanilla,
            ),
            command("TestPing", OP_PING, vec![], ParseKind::Vanilla),
            // like SetEssential and AddItem, checked against the forms' record types
            command(
                "TestSetEssential",
                OP_SET_ESSENTIAL,
                vec![labeled(0x19, "Actor Base"), param(0x01)],
                ParseKind::Vanilla,
            ),
            command(
                "TestAddItem",
                OP_ADD_ITEM,
                vec![labeled(0x32, "ObjectID"), param(0x01)],
                ParseKind::Vanilla,
            ),
            // a parameter type geckcmp knows nothing about
            command("TestOdd", OP_ODD, vec![param(0x99)], ParseKind::Vanilla),
            // a plugin command with an actor-base parameter, parsed by xNVSE
            command(
                "TestPluginBase",
                OP_PLUGIN_BASE,
                vec![param(0x19)],
                ParseKind::Nvse,
            ),
            // the same parameter, parsed by xNVSE's expression parser: only "is a form"
            command(
                "TestExprBase",
                OP_EXPR_BASE,
                vec![param(0x19)],
                ParseKind::Expression,
            ),
            // an actor base (type 0x19) and an integer, like SetEssential
            command(
                "TestEssential",
                OP_ESSENTIAL,
                vec![param(0x19), param(0x01)],
                ParseKind::Vanilla,
            ),
            // what TestPing was before a newer version replaced it, like CallAfterSeconds_OLD
            command("TestPing_OLD", OP_PING_OLD, vec![], ParseKind::Vanilla),
            // a JIP LN command xNVSE later took the name of, like JIP_ar_Cat
            command("JIP_TestPing", OP_PING_JIP, vec![], ParseKind::Vanilla),
            // stored under a name no script can write: Mock::shadowed hands it out
            command(
                "TestPing (earlier)",
                OP_PING_SHADOW,
                vec![],
                ParseKind::Vanilla,
            ),
            // a string and an xNVSE double (type 0x2C), like JIP's AuxVarSetFlt
            command(
                "TestSetDouble",
                OP_SET_DOUBLE,
                vec![param(0x00), param(0x2C)],
                ParseKind::Nvse,
            ),
            // an output variable (type 0x2D), like xNVSE's WorldToScreen
            command(
                "TestOut",
                OP_OUT,
                vec![Param {
                    optional: true,
                    ..param(0x2D)
                }],
                ParseKind::Nvse,
            ),
            // an axis (type 0x08), like GetPos
            command(
                "TestGetPos",
                0x120E,
                vec![labeled(0x08, "Axis")],
                ParseKind::Vanilla,
            ),
            // a format string, its optional variables, then a required integer, like sv_Count
            command(
                "TestFmt",
                0x120F,
                vec![
                    labeled(0x00, "format string"),
                    Param {
                        optional: true,
                        ..param(0x02)
                    },
                    Param {
                        optional: true,
                        ..param(0x02)
                    },
                    labeled(0x01, "stringVar"),
                ],
                ParseKind::Nvse,
            ),
            // two integers
            command(
                "TestNum",
                OP_NUM,
                vec![param(0x01), param(0x01)],
                ParseKind::Vanilla,
            ),
            // a string (type 0x00)
            command(
                "TestLookup",
                OP_LOOKUP,
                vec![param(0x00)],
                ParseKind::Vanilla,
            ),
            command(
                "TestGetStat",
                OP_STAT,
                vec![param(MISC_STAT)],
                ParseKind::Vanilla,
            ),
            command(
                "ShowMessage",
                OP_MSG,
                vec![param(0x03)],
                ParseKind::Special("ShowMessage".into()),
            ),
        ];
        let special = |name: &str, op: u16, kind: &str| {
            command(name, op, vec![], ParseKind::Special(kind.into()))
        };
        let commands = commands.into_iter().chain([
            special("while", OP_WHILE, "while"),
            special("ForEach", 0x153D, "while"),
            // an array, a variable, and an optional number or string variable, like xNVSE's
            command(
                "ForEachAlt",
                OP_FOREACH_ALT,
                vec![
                    param(0x8040),
                    param(0x0800_0400),
                    Param {
                        optional: true,
                        ..param(0x0800_2400)
                    },
                ],
                ParseKind::Special("while".into()),
            ),
            special("loop", OP_LOOP, "loop"),
            special("continue", OP_CONTINUE, "continue"),
            special("break", OP_BREAK, "continue"),
            special("Call", OP_CALL, "Call"),
            special("Let", 0x1539, "Let"),
            command("eval", 0x153A, vec![param(0x8002)], ParseKind::Expression),
            command(
                "SetFunctionValue",
                OP_SET_VALUE,
                vec![param(0x804D)],
                ParseKind::Expression,
            ),
            command(
                "TestRun",
                OP_RUN,
                vec![param(0x8008)],
                ParseKind::Expression,
            ),
        ]);
        let blocks = [
            command("GameMode", 0, vec![], ParseKind::Vanilla),
            // a block with a required argument, like OnTriggerEnter
            command(
                "OnTest",
                2,
                vec![labeled(0x04, "ObjectRef")],
                ParseKind::Vanilla,
            ),
            command("Function", 0x0D, vec![], ParseKind::Vanilla),
        ];
        Mock {
            commands: commands
                .into_iter()
                .map(|c| (c.name.to_lowercase(), c))
                .collect(),
            blocks: blocks
                .into_iter()
                .map(|c| (c.name.to_lowercase(), c))
                .collect(),
            forms: [
                ("testitem", ITEM),
                ("testmsg", MSG),
                ("testfn", FUNC),
                ("testquest", QUEST),
                ("testdup", ITEM),
                ("testplaced", PLACED),
                ("testshort", SHORT),
                ("testmisc", T_MISC),
                ("testnpc", T_NPC),
                ("testactor", T_ACTOR),
                ("testmiscref", T_MISC_REF),
                ("testquestonly", T_QUEST),
                ("testtempref", T_TEMP_REF),
                ("testglobal", T_GLOBAL),
            ]
            .into_iter()
            .map(|(n, f)| (n.to_string(), f))
            .collect(),
            stats: [
                ("quests done", 0),
                ("places found", 1),
                ("times hooked", 10),
            ]
            .into_iter()
            .map(|(n, i)| (n.to_string(), i))
            .collect(),
        }
    }
}

impl Env for Mock {
    fn command(&self, name: &str) -> Option<&Command> {
        self.commands.get(&name.to_lowercase())
    }

    fn shadowed(&self, name: &str) -> Vec<&Command> {
        let shadow = self.commands.get("testping (earlier)");
        shadow
            .filter(|_| name.eq_ignore_ascii_case("TestPing"))
            .into_iter()
            .collect()
    }

    fn block(&self, name: &str) -> Option<&Command> {
        self.blocks.get(&name.to_lowercase())
    }

    fn form(&self, editor_id: &str) -> Option<Form> {
        let lower = editor_id.to_lowercase();
        let form_id = if lower == "player" || lower == "playerref" {
            PLAYER
        } else {
            *self.forms.get(&lower)?
        };
        Some(Form {
            form_id,
            kind: if form_id == T_GLOBAL {
                FormKind::Global
            } else {
                FormKind::Other
            },
        })
    }

    fn forms(&self, editor_id: &str) -> Vec<Form> {
        // `TestDup` is defined twice, by two files: MSG's form, then ITEM's (the default)
        if editor_id.eq_ignore_ascii_case("TestDup") {
            return [MSG, ITEM]
                .map(|form_id| Form {
                    form_id,
                    kind: FormKind::Other,
                })
                .to_vec();
        }
        self.form(editor_id).into_iter().collect()
    }

    fn form_by_id(&self, form_id: u32) -> Option<Form> {
        (form_id == PLAYER || self.forms.values().any(|&f| f == form_id)).then_some(Form {
            form_id,
            kind: FormKind::Other,
        })
    }

    fn script_vars(&self, form_id: u32) -> Option<Vec<Var>> {
        (form_id == QUEST).then(|| {
            vec![Var {
                name: "iKey".into(),
                index: 3,
                kind: geckcmp_compiler::VarKind::Int,
                type_byte: 1,
            }]
        })
    }

    fn base_form(&self, form_id: u32) -> Option<u32> {
        match form_id {
            PLACED => Some(ITEM),
            T_ACTOR => Some(T_NPC),
            T_MISC_REF => Some(T_MISC),
            _ => None,
        }
    }

    fn form_sig(&self, form_id: u32) -> Option<[u8; 4]> {
        Some(*match form_id {
            PLAYER => b"ACHR",
            PLAYER_BASE => b"NPC_",
            T_MISC => b"MISC",
            T_NPC => b"NPC_",
            T_ACTOR => b"ACHR",
            T_MISC_REF => b"REFR",
            T_QUEST => b"QUST",
            T_TEMP_REF => b"REFR",
            T_GLOBAL => b"GLOB",
            _ => return None,
        })
    }

    fn form_flags(&self, form_id: u32) -> Option<u32> {
        match form_id {
            T_TEMP_REF => Some(0),
            T_ACTOR | T_MISC_REF => Some(0x400),
            _ => None,
        }
    }

    fn form_origin(&self, form_id: u32) -> Option<FormOrigin> {
        (form_id == T_MISC_REF).then(|| FormOrigin {
            file: "Some.esm".into(),
            editor_id: Some("SomeRef".into()),
        })
    }

    fn enum_value(&self, type_id: u32, name: &str) -> Option<u16> {
        (type_id == MISC_STAT)
            .then(|| self.stats.get(&name.to_lowercase()).copied())
            .flatten()
    }
}

/// Compile a GameMode block holding `body`.
fn build(body: &str, prior: &Prior) -> Compiled {
    let source = format!("scn TestScript\r\nbegin GameMode\r\n{body}\r\nend\r\n");
    compile(&source, &Mock::new(), prior).unwrap_or_else(|e| panic!("{e}"))
}

fn code(body: &str) -> Vec<u8> {
    build(body, &Prior::default()).code
}

/// Does `hay` contain `needle`?
fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn colon_separates_arguments_like_a_comma() {
    let plain = code("TestGive TestItem 3");
    assert_eq!(code("TestGive TestItem, 3"), plain);
    assert_eq!(code("TestGive TestItem: 3"), plain);
    // a trailing colon (a typo for `;`) is ignored
    assert_eq!(code("ShowMessage TestMsg:"), code("ShowMessage TestMsg"));
}

#[test]
fn backtick_lines_are_ignored() {
    let plain = code("TestPing");
    assert_eq!(code("``\r\nTestPing"), plain);
    assert_eq!(code("TestPing\r\n` ` `"), plain);
}

#[test]
fn misc_stat_names_compile_to_their_index() {
    // standalone: count 1, then the stat's index as a u16
    let c = code("TestGetStat \"Places Found\"");
    let mut stmt = OP_STAT.to_le_bytes().to_vec();
    stmt.extend_from_slice(&[4, 0, 1, 0, 1, 0]);
    assert!(has(&c, &stmt), "{c:02x?}");

    // in an expression: X, opcode, argument length, count 1, index 10
    let c = code("if TestGetStat \"Times Hooked\" > 0\r\nTestPing\r\nendif");
    let mut call = vec![b'X'];
    call.extend_from_slice(&OP_STAT.to_le_bytes());
    call.extend_from_slice(&[4, 0, 1, 0, 10, 0]);
    assert!(has(&c, &call), "{c:02x?}");

    let bad = "scn T\r\nbegin GameMode\r\nTestGetStat \"No Such Stat\"\r\nend\r\n";
    assert!(compile(bad, &Mock::new(), &Prior::default()).is_err());
}

/// A reference list holding the player twice (entries 1 and 3), as edit history leaves it.
fn player_twice() -> Prior {
    Prior {
        refs: vec![
            RefEntry::Form(PLAYER),
            RefEntry::Form(ITEM),
            RefEntry::Form(PLAYER),
        ],
        ..Default::default()
    }
}

/// `ref.TestPing` with the reference at list entry `r` (1-based): the `1C` prefix, then the
/// command with no payload.
fn prefix(r: u16) -> Vec<u8> {
    let mut p = vec![0x1C, 0];
    p.extend_from_slice(&r.to_le_bytes());
    p.extend_from_slice(&OP_PING.to_le_bytes());
    p.extend_from_slice(&[0, 0]);
    p
}

const BOTH: &str = "player.TestPing\r\nPlayerREF.TestPing";

#[test]
fn duplicate_reference_default_rule() {
    // with no existing code: `player` takes the first copy, `PlayerREF` the last
    let out = build(BOTH, &player_twice());
    assert!(has(&out.code, &[prefix(1), prefix(3)].concat()));
    assert_eq!(out.refs, player_twice().refs, "no entry added");
}

#[test]
fn duplicate_reference_choice_follows_existing_code() {
    // the record's code has the spellings the other way round: keep that
    let default = build(BOTH, &player_twice()).code;
    let at = default
        .windows(4)
        .position(|w| w == &prefix(1)[..4])
        .unwrap();
    let mut swapped = default.clone();
    swapped[at + 2] = 3; // player.
    swapped[at + 8 + 2] = 1; // PlayerREF. (the next 8-byte statement)
    assert_ne!(swapped, default);

    let prior = Prior {
        code: swapped.clone(),
        ..player_twice()
    };
    assert_eq!(build(BOTH, &prior).code, swapped);

    // after an edit the choice still holds: the new line uses the same copy as the old ones
    let edited = build(&format!("{BOTH}\r\nplayer.TestPing"), &prior).code;
    assert!(
        has(&edited, &[prefix(3), prefix(1), prefix(3)].concat()),
        "{edited:02x?}"
    );
}

#[test]
fn continue_and_break_are_bare_commands() {
    let c = code("short i\r\nwhile i < 3\r\nset i to i + 1\r\ncontinue\r\nbreak\r\nloop");
    for op in [OP_CONTINUE, OP_BREAK] {
        let mut stmt = op.to_le_bytes().to_vec();
        stmt.extend_from_slice(&[0, 0]);
        assert!(has(&c, &stmt), "{c:02x?}");
    }
    // only inside a loop
    let bad = "scn T\r\nbegin GameMode\r\ncontinue\r\nend\r\n";
    assert!(compile(bad, &Mock::new(), &Prior::default()).is_err());
}

#[test]
fn call_arguments_may_be_separated_by_commas() {
    let plain = code("Call TestFn 20 20");
    assert_eq!(code("Call TestFn, 20, 20"), plain);
    assert_eq!(code("Call TestFn 20, 20"), plain);
}

/// Compile a whole script (no wrapping block).
fn whole(source: &str) -> Compiled {
    compile(source, &Mock::new(), &Prior::default()).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn typed_function_parameters_declare_variables() {
    let typed = whole("scn T\r\nBegin Function {ref rItem, int iCount}\r\nTestPing\r\nEnd\r\n");
    let plain = whole(
        "scn T\r\nref rItem\r\nint iCount\r\nBegin Function {rItem, iCount}\r\nTestPing\r\nEnd\r\n",
    );
    assert_eq!(typed.code, plain.code);
    // same variables, but declared in the header they store xNVSE's type (ref 4, int 1)
    // where a classic declaration stores 0 for a ref
    let bytes = |c: &Compiled| c.vars.iter().map(|v| v.type_byte).collect::<Vec<_>>();
    assert_eq!(bytes(&typed), [4, 1]);
    assert_eq!(bytes(&plain), [0, 1]);
    let names = |c: &Compiled| {
        c.vars
            .iter()
            .map(|v| (v.index, v.name.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&typed), names(&plain));
    // already declared: the type in the header changes nothing
    let both = whole(
        "scn T\r\nref rItem\r\nint iCount\r\nBegin Function {ref rItem, int iCount}\r\nTestPing\r\nEnd\r\n",
    );
    assert_eq!(both.code, plain.code);
    assert_eq!(both.vars, plain.vars);
}

#[test]
fn hex_form_ids_name_forms() {
    // bare: 6 to 8 hex digits, when no editor ID matches
    assert_eq!(code("TestGive 01000800 3"), code("TestGive TestItem 3"));
    let short = "scn T\r\nbegin GameMode\r\nTestGive 800 3\r\nend\r\n";
    assert!(compile(short, &Mock::new(), &Prior::default()).is_err());
    // quoted, any length: before a `.`, and as an operand in a vanilla expression
    assert_eq!(code("\"1000800\".TestPing"), code("TestItem.TestPing"));
    assert_eq!(
        code("ref r\r\nset r to \"01000800\""),
        code("ref r\r\nset r to TestItem")
    );
    // after a command it is a string argument, even when a record has that FormID
    // (TestLookup takes a string: its argument is written as text, length then bytes)
    let as_arg = code("ref r\r\nset r to TestLookup \"01000800\"");
    assert!(has(&as_arg, b"\x08\x0001000800"), "{as_arg:02x?}");
    // a quoted FormID with no record stays a string
    let none = "scn T\r\nbegin GameMode\r\n\"1000900\".TestPing\r\nend\r\n";
    assert!(compile(none, &Mock::new(), &Prior::default()).is_err());
}

/// `F`, the length (u32) and a nested script: scn, `Begin Function {}`, `body`, End.
fn function_blob(body: &[u8]) -> Vec<u8> {
    let mut inner = vec![0x1D, 0, 0, 0];
    // Begin: event 0x0D, block length (body + End), parameters: version 1, none, no arrays
    inner.extend_from_slice(&[0x10, 0, 9, 0, 0x0D, 0]);
    inner.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
    inner.extend_from_slice(&[1, 0, 0]);
    inner.extend_from_slice(body);
    inner.extend_from_slice(&[0x11, 0, 0, 0]);
    let mut out = vec![b'F'];
    out.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    out.extend(inner);
    out
}

/// `TestRun` with one argument: count 1, then the argument's length (counting itself) and bytes.
fn run_statement(arg: &[u8]) -> Vec<u8> {
    let mut p = vec![1];
    p.extend_from_slice(&(arg.len() as u16 + 2).to_le_bytes());
    p.extend_from_slice(arg);
    let mut s = OP_RUN.to_le_bytes().to_vec();
    s.extend_from_slice(&(p.len() as u16).to_le_bytes());
    s.extend(p);
    s
}

#[test]
fn arrow_function_is_a_nested_script() {
    // the body sets the function's value: SetFunctionValue, count 1, sized expression
    // `X`, no calling reference, the command, its argument length (4) and count (0)
    let mut expr = vec![b'X', 0, 0];
    expr.extend_from_slice(&OP_PING.to_le_bytes());
    expr.extend_from_slice(&[4, 0, 0, 0]);
    let mut set = OP_SET_VALUE.to_le_bytes().to_vec();
    set.extend_from_slice(&(expr.len() as u16 + 3).to_le_bytes());
    set.push(1);
    set.extend_from_slice(&(expr.len() as u16 + 2).to_le_bytes());
    set.extend(expr);
    let want = run_statement(&function_blob(&set));
    let c = code("TestRun ({} => TestPing)");
    assert!(has(&c, &want), "{c:02x?}\nwant {want:02x?}");
}

#[test]
fn inline_function_is_a_nested_script() {
    let mut body = OP_PING.to_le_bytes().to_vec();
    body.extend_from_slice(&[0, 0]);
    let body = [body.clone(), body].concat();
    let want = run_statement(&function_blob(&body));
    let c = code("TestRun (begin function {}\r\n\tTestPing\r\n\r\n\tTestPing ; two\r\nend)");
    assert!(has(&c, &want), "{c:02x?}\nwant {want:02x?}");
}

#[test]
fn inline_function_statements_do_not_count_toward_outer_jumps() {
    // an `if` around one statement jumps over one statement, however long its function is
    let plain = code("short x\r\nif x\r\nTestPing\r\nendif");
    let lambda = code(
        "short x\r\nif x\r\nTestRun (begin function {}\r\nTestPing\r\nTestPing\r\nend)\r\nendif",
    );
    // `if`: opcode 0x16, length, then the jump count (u16)
    let jump = |c: &[u8]| {
        let at = c.windows(2).position(|w| w == [0x16, 0]).unwrap();
        u16::from_le_bytes([c[at + 4], c[at + 5]])
    };
    assert_eq!(jump(&lambda), jump(&plain));
}

#[test]
fn double_arguments_are_written_like_floats() {
    // count 2, the string (length, bytes), then `z` and the number as an f64
    let mut want = OP_SET_DOUBLE.to_le_bytes().to_vec();
    let mut p = vec![2, 0, 3, 0];
    p.extend_from_slice(b"*_a");
    p.push(b'z');
    p.extend_from_slice(&1.0f64.to_le_bytes());
    want.extend_from_slice(&(p.len() as u16).to_le_bytes());
    want.extend(p);
    let c = code("TestSetDouble \"*_a\" 1");
    assert!(has(&c, &want), "{c:02x?}\nwant {want:02x?}");
    // a variable is written as a variable
    let v = code("float f\r\nTestSetDouble \"*_a\" f");
    assert!(has(&v, &[b'f', 1, 0]), "{v:02x?}");
}

#[test]
fn declarations_inside_let_and_foreach() {
    // `let int x := 5` declares x on the spot; the code is that of `let x := 5`
    let inline = whole("scn T\r\nbegin GameMode\r\nlet int x := 5\r\nend\r\n");
    let classic = whole("scn T\r\nint x\r\nbegin GameMode\r\nlet x := 5\r\nend\r\n");
    assert_eq!(inline.code, classic.code);
    assert_eq!(inline.vars.len(), 1);
    assert_eq!(inline.vars[0].name, "x");
    // `int x = 5` on its own line: a declaration with an assignment
    let assigned = whole("scn T\r\nbegin GameMode\r\nint x = 5\r\nend\r\n");
    assert_eq!(assigned.code, classic.code);
    // declaring again inside `let` keeps the existing variable
    let again = whole("scn T\r\nint x\r\nbegin GameMode\r\nlet int x := 5\r\nend\r\n");
    assert_eq!(again.vars.len(), 1);
}

#[test]
fn commas_between_arguments_in_vanilla_expressions() {
    let plain = code("short x\r\nif TestGive TestItem 3 > x\r\nTestPing\r\nendif");
    let comma = code("short x\r\nif TestGive TestItem, 3 > x\r\nTestPing\r\nendif");
    assert_eq!(comma, plain);
}

#[test]
fn equals_assigns_inside_xnvse_expressions() {
    let assign = code("short x\r\nif eval (x = 5) > 0\r\nTestPing\r\nendif");
    let walrus = code("short x\r\nif eval (x := 5) > 0\r\nTestPing\r\nendif");
    assert_eq!(assign, walrus);
}

#[test]
fn parenthesized_string_argument_is_an_expression() {
    // count 2, then the string argument as `ff ff`, its length and an xNVSE expression
    let c = code("TestSetDouble (\"a\") 1");
    let mut want = OP_SET_DOUBLE.to_le_bytes().to_vec();
    want.extend_from_slice(&[0, 0]); // the length, checked below
    let at = c
        .windows(2)
        .position(|w| w == &want[..2])
        .expect("statement");
    assert_eq!(&c[at + 4..at + 8], &[2, 0, 0xFF, 0xFF], "{c:02x?}");
}

#[test]
fn ref_declaration_with_assignment_is_one_statement() {
    // `ref r = x` inside an `if` is one `let` statement: the `if` jumps over one statement,
    // as it would over a plain `let` (a bare `ref r` line counts as one of its own)
    let decl =
        whole("scn T\r\nshort x\r\nbegin GameMode\r\nif x\r\nref r = TestItem\r\nendif\r\nend\r\n");
    let plain = whole(
        "scn T\r\nshort x\r\nref r\r\nbegin GameMode\r\nif x\r\nlet r := TestItem\r\nendif\r\nend\r\n",
    );
    assert_eq!(decl.code, plain.code);
    // a newer declaration: xNVSE's type byte for a ref
    assert_eq!(
        decl.vars.iter().find(|v| v.name == "r").unwrap().type_byte,
        4
    );
}

#[test]
fn percent_q_is_a_quote_in_xnvse_strings() {
    let c = code("TestSetDouble \"a%qb\" 1");
    assert!(has(&c, &[3, 0, b'a', b'"', b'b']), "{c:02x?}");
}

#[test]
fn function_array_list_follows_the_existing_header() {
    let src = "scn T\r\narray_var a\r\nBegin Function {}\r\nTestPing\r\nEnd\r\n";
    // a new script lists no local arrays (as older xNVSE versions write it)
    let fresh = whole(src).code;
    let head = |c: &[u8]| {
        let at = c
            .windows(4)
            .position(|w| w == [0x10, 0, 9, 0])
            .unwrap_or(usize::MAX);
        at
    };
    assert_ne!(head(&fresh), usize::MAX, "{fresh:02x?}");
    // a record whose header lists `a` (index 1), as newer versions write it, keeps that
    let at = head(&fresh);
    let mut listed = fresh.clone();
    listed[at + 2] = 11; // header payload grows by 2
    let tail = at + 4 + 2 + 4 + 2; // after event, block length, version and count
    listed.splice(tail..tail + 1, [1, 1, 0]);
    let prior = Prior {
        vars: vec![("a".into(), 1, 0)],
        last_index: 1,
        code: listed.clone(),
        ..Default::default()
    };
    let again = compile(src, &Mock::new(), &prior).unwrap();
    assert_eq!(again.code, listed, "{:02x?}", again.code);
}

#[test]
fn function_array_list_keeps_an_array_parameter() {
    // newer xNVSE versions list an array parameter as a local array too
    let src = "scn T\r\narray_var a\r\nBegin Function {a}\r\nTestPing\r\nEnd\r\n";
    let fresh = whole(src).code;
    let at = fresh
        .windows(4)
        .position(|w| w == [0x10, 0, 12, 0])
        .unwrap_or_else(|| panic!("{fresh:02x?}"));
    let mut listed = fresh.clone();
    listed[at + 2] = 14;
    // after event, block length, version, count and the one parameter (index u16, type)
    let tail = at + 4 + 2 + 4 + 2 + 3;
    listed.splice(tail..tail + 1, [1, 1, 0]);
    let prior = Prior {
        vars: vec![("a".into(), 1, 0)],
        last_index: 1,
        code: listed.clone(),
        ..Default::default()
    };
    let again = compile(src, &Mock::new(), &prior).unwrap();
    assert_eq!(again.code, listed, "{:02x?}", again.code);
}

#[test]
fn quest_variable_as_an_argument_inside_if() {
    // the argument is the quest's reference and its variable: `r`, entry, `s`, index 3
    let c = code("if TestNum TestQuest.iKey 1 > 0\r\nTestPing\r\nendif");
    assert!(has(&c, &[b'r', 1, 0, b's', 3, 0]), "{c:02x?}");
}

#[test]
fn commas_before_negative_numbers_and_after_commands() {
    let plain = code("short x\r\nif TestNum 1 -1 > x\r\nTestPing\r\nendif");
    assert_eq!(
        code("short x\r\nif TestNum 1, -1 > x\r\nTestPing\r\nendif"),
        plain
    );
    // inside an xNVSE expression a comma may also follow the command
    let nv = code("short x\r\nlet x := TestNum 1 2");
    assert_eq!(code("short x\r\nlet x := TestNum, 1, 2"), nv);
}

#[test]
fn parenthesized_argument_inside_a_vanilla_expression() {
    // `ff ff`, the length, then an xNVSE expression
    let c = code("short x\r\nif TestNum (x) 2 > 0\r\nTestPing\r\nendif");
    assert!(has(&c, &[2, 0, 0xFF, 0xFF]), "{c:02x?}");
}

#[test]
fn eval_takes_a_whole_expression() {
    assert_eq!(
        code("short x\r\neval x = 5"),
        code("short x\r\neval x := 5")
    );
}

#[test]
fn string_variable_argument_is_written_as_text() {
    // `$sv` for a string parameter: its text, length then bytes
    let c = code("string_var sv\r\nref x\r\nset x to TestLookup $sv");
    assert!(has(&c, &[3, 0, b'$', b's', b'v']), "{c:02x?}");
}

#[test]
fn hex_and_binary_literals_are_numbers() {
    assert_eq!(
        code("short x\r\nlet x := 0b100"),
        code("short x\r\nlet x := 4")
    );
    assert_eq!(
        code("short x\r\nlet x := 0x1059"),
        code("short x\r\nlet x := 4185")
    );
}

#[test]
fn variable_letter_follows_the_type_byte() {
    // a string variable (type byte 1) is written `s`, a float (0) `f`
    let c = code("string_var sv\r\nfloat f\r\nif TestNum sv f > 0\r\nTestPing\r\nendif");
    assert!(has(&c, &[b's', 1, 0, b'f', 2, 0]), "{c:02x?}");
}

#[test]
fn arrow_function_body_may_be_an_assignment() {
    let assign = code("short x\r\nTestRun ({} => x = 1)");
    assert_eq!(assign, code("short x\r\nTestRun ({} => x := 1)"));
}

#[test]
fn foreachalt_passes_values_into_variables() {
    let c = code(
        "array_var a
int v
string_var k
ForEachAlt a v k
break
loop",
    );
    // opcode, length, the end-of-loop offset, then three sized arguments: each a variable
    let at = c
        .windows(2)
        .position(|w| w == OP_FOREACH_ALT.to_le_bytes())
        .unwrap();
    let args = &c[at + 8..];
    assert_eq!(args[0], 3, "{c:02x?}");
    let var = |kind: u8, index: u8| [8, 0, b'V', kind, 0, 0, index, 0];
    assert_eq!(&args[1..9], &var(3, 1));
    assert_eq!(&args[9..17], &var(1, 2));
    assert_eq!(&args[17..25], &var(2, 3));
    // the offset points past `loop`, to the block's End
    let end = u32::from_le_bytes(c[at + 4..at + 8].try_into().unwrap()) as usize;
    assert_eq!(end, c.len() - 4, "{c:02x?}");
    // the key is optional
    let c = code(
        "array_var a
ref r
ForEachAlt a r
loop",
    );
    assert!(has(&c, &OP_FOREACH_ALT.to_le_bytes()), "{c:02x?}");
}

#[test]
fn foreachalt_checks_its_variables() {
    let (_, m) = body_error(
        "array_var a
ForEachAlt a 5
loop",
    );
    assert_eq!(m, "Invalid expression for parameter 2. Expected Variable.");
    let (_, m) = body_error(
        "array_var a
int v
array_var k
ForEachAlt a v k
loop",
    );
    assert_eq!(
        m,
        "Invalid expression for parameter 3. Expected StringVar or NumericVar."
    );
    let (_, m) = body_error(
        "array_var a
ForEachAlt a
loop",
    );
    assert!(m.contains("missing"), "{m}");
}

#[test]
fn foreachalt_notes_that_the_geck_refuses_it() {
    let out = build(
        "array_var a
int v
ForEachAlt a v
loop",
        &Prior::default(),
    );
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert_eq!(out.info.len(), 1, "{:?}", out.info);
    assert_eq!(out.info[0].0, 5);
    assert!(out.info[0].1.contains("GECK"), "{:?}", out.info);
    // foreach over an array is plain GECK syntax: nothing to say
    let out = build(
        "array_var a
array_var e
foreach e <- a
loop",
        &Prior::default(),
    );
    assert!(out.info.is_empty(), "{:?}", out.info);
}

#[test]
fn foreach_in_parentheses() {
    let src = |s: &str| format!("array_var b\r\n{s}\r\nloop");
    assert_eq!(
        code(&src("foreach (array_var a <- b)")),
        code(&src("foreach array_var a <- b"))
    );
}

#[test]
fn string_variable_argument_inside_xnvse_expressions() {
    let c = code("string_var sv\r\nref r\r\nlet r := TestLookup $sv");
    assert!(has(&c, &[3, 0, b'$', b's', b'v']), "{c:02x?}");
}

#[test]
fn editor_id_defined_twice_follows_the_reference_list() {
    // with nothing to go by, the last definition (ITEM) is used
    let fresh = build("TestGive TestDup 1", &Prior::default());
    assert_eq!(fresh.refs, [RefEntry::Form(ITEM)]);
    // a record that already references the other definition (MSG) keeps it
    let prior = Prior {
        refs: vec![RefEntry::Form(MSG)],
        ..Default::default()
    };
    let kept = build("TestGive TestDup 1", &prior);
    assert_eq!(kept.refs, [RefEntry::Form(MSG)]);
}

#[test]
fn output_variable_parameter_is_the_variable() {
    // type 0x2D (WorldToScreen's outputs): the variable itself, `f` and its index
    let c = code("float fx\r\nTestOut fx");
    let mut want = OP_OUT.to_le_bytes().to_vec();
    want.extend_from_slice(&[5, 0, 1, 0, b'f', 1, 0]);
    assert!(has(&c, &want), "{c:02x?}");
}

#[test]
fn redeclaration_inside_a_lambda_gets_a_new_variable() {
    let c = build(
        "float fv\r\nTestRun (begin function {}\r\nfloat fv\r\nset fv to 1\r\nend)",
        &Prior::default(),
    );
    let fv: Vec<u32> = c
        .vars
        .iter()
        .filter(|v| v.name == "fv")
        .map(|v| v.index)
        .collect();
    assert_eq!(fv, [1, 2]);
    // the code inside still reads the first one
    let outside = code("float fv\r\nset fv to 1");
    let set = &outside[outside.len() - 13..];
    assert!(has(&c.code, &set[..8]), "{:02x?}", c.code);
}

#[test]
fn no_arguments_follow_the_record_when_parameters_changed() {
    let op = OP_OUT.to_le_bytes();
    // the parameters are optional now, so a fresh compile writes a count of 0
    let counted = [op[0], op[1], 2, 0, 0, 0];
    assert!(has(&code("TestOut"), &counted));
    // compiled when the command took no parameters: no count
    let prior = Prior {
        code: vec![op[0], op[1], 0, 0],
        ..Default::default()
    };
    let c = build("TestOut", &prior).code;
    assert!(
        has(&c, &[op[0], op[1], 0, 0]) && !has(&c, &counted),
        "{c:02x?}"
    );
}

#[test]
fn arrow_function_body_ends_at_a_comma() {
    let c = code("short x\r\nTestRun ({} => x > 0, x > 2)");
    assert_eq!(c, code("short x\r\nTestRun ({} => x > 0)"));
}

#[test]
fn extra_number_in_an_expression_is_one_more_operand() {
    let c = code("short x\r\nif TestNum 1 2 3 == x\r\nendif");
    assert!(has(&c, b" 3 "), "{c:02x?}");
}

#[test]
fn dollar_before_parentheses_is_an_argument_of_its_own() {
    // `$` as a one-character string, then the parentheses as the next argument
    let c = code("float f\r\nshort x\r\nlet f := TestSetDouble $(x)");
    assert!(has(&c, &[2, 0, 1, 0, b'$', 0xFF, 0xFF]), "{c:02x?}");
}

#[test]
fn let_inside_an_expression_is_a_call() {
    let c = code("short x\r\neval x && (let x += 1)");
    let let_op = 0x1539u16.to_le_bytes();
    assert!(has(&c, &[b'X', 0, 0, let_op[0], let_op[1]]), "{c:02x?}");
}

#[test]
fn underscore_block_compiles_with_the_compiler_override() {
    let src = "scn TestScript\r\nshort x\r\nbegin _GameMode\r\nTestNum x 2\r\nend\r\n";
    let c = compile(src, &Mock::new(), &Prior::default()).unwrap().code;
    // @PushExecutionContext after the header, @PopExecutionContext before End
    assert!(has(&c, &[0x4D, 0x15, 0, 0]), "{c:02x?}");
    assert!(has(&c, &[0x4E, 0x15, 0, 0, 0x11, 0]), "{c:02x?}");
    // arguments are xNVSE expressions: FFFF, then the count
    let op = OP_NUM.to_le_bytes();
    assert!(
        has(&c, &[op[0], op[1]]) && has(&c, &[0xFF, 0xFF, 2]),
        "{c:02x?}"
    );
}

#[test]
fn operand_after_an_operand_is_written_as_is() {
    // `set x to x TestPing`: a missing `+`; the GECK writes both operands, no operator
    let c = code("short x\r\nset x to x TestPing");
    let op = OP_PING.to_le_bytes();
    assert!(has(&c, &[b' ', b'X', op[0], op[1], 0, 0]), "{c:02x?}");
}

#[test]
fn set_with_a_reference_prefix() {
    let c = code("TestQuest.Set TestQuest.iKey to 0");
    assert!(has(&c, &[0x1C, 0, 1, 0, 0x15, 0]), "{c:02x?}");
}

#[test]
fn replaced_command_follows_the_record() {
    assert!(has(&code("TestPing"), &OP_PING.to_le_bytes()));
    // a record compiled before the command was replaced has the old opcode
    let prior = Prior {
        code: OP_PING_OLD.to_le_bytes().to_vec(),
        ..Default::default()
    };
    let c = build("TestPing", &prior).code;
    assert!(has(&c, &OP_PING_OLD.to_le_bytes()), "{c:02x?}");
}

#[test]
fn command_renamed_for_jip_follows_the_record() {
    // xNVSE 6.4.6 added its own ar_Cat and renamed JIP LN's to JIP_ar_Cat: a record compiled
    // before that has JIP's opcode
    let prior = Prior {
        code: OP_PING_JIP.to_le_bytes().to_vec(),
        ..Default::default()
    };
    let c = build("TestPing", &prior).code;
    assert!(has(&c, &OP_PING_JIP.to_le_bytes()), "{c:02x?}");
    // one compiled with the new command keeps it
    let prior = Prior {
        code: OP_PING.to_le_bytes().to_vec(),
        ..Default::default()
    };
    let c = build("TestPing", &prior).code;
    assert!(has(&c, &OP_PING.to_le_bytes()), "{c:02x?}");
}

#[test]
fn command_registered_twice_follows_the_record() {
    // two plugins register SetLinkedReference (0x2281 and 0x2634): a record compiled with the
    // earlier one keeps it
    let prior = Prior {
        code: OP_PING_SHADOW.to_le_bytes().to_vec(),
        ..Default::default()
    };
    let c = build("TestPing", &prior).code;
    assert!(has(&c, &OP_PING_SHADOW.to_le_bytes()), "{c:02x?}");
    assert!(has(&code("TestPing"), &OP_PING.to_le_bytes()));
}

#[test]
fn missing_operand_keeps_the_operator() {
    // `a && && b`: the GECK's operator stack pops the first && when it meets the second, so
    // the postfix is `a && b &&`
    let c = code(
        "short a
short b
if a && && b
endif",
    );
    assert!(has(&c, b" s\x01\x00 && s\x02\x00 &&"), "{c:02x?}");
}

#[test]
fn double_minus_pops_the_first() {
    let c = code(
        "short a
if a <= --60
endif",
    );
    assert!(has(&c, b" ~ 60 ~ <="), "{c:02x?}");
    // one minus is unchanged
    assert!(has(
        &code(
            "short a
if a <= -60
endif"
        ),
        b" 60 ~ <="
    ));
}

#[test]
fn comma_after_a_number_stays_in_it() {
    let c = code("short a\r\nif a == 1, a == 2\r\nendif");
    assert!(has(&c, b" 1,"), "{c:02x?}");
}

#[test]
fn axis_reads_the_first_letter() {
    assert_eq!(code("TestGetPos zang"), code("TestGetPos z"));
    assert!(!build("TestGetPos zang", &Prior::default())
        .warnings
        .is_empty());
}

#[test]
fn extra_argument_to_a_vanilla_command_is_ignored() {
    let src = |b: &str| format!("scn T\r\nbegin OnTest {b}\r\nend\r\n");
    let one = compile(&src("TestMiscRef"), &Mock::new(), &Prior::default()).unwrap();
    let two = compile(
        &src("TestMiscRef TestMiscRef"),
        &Mock::new(),
        &Prior::default(),
    )
    .unwrap();
    assert_eq!(one.code, two.code);
    assert_eq!(two.warnings.len(), 1, "{:?}", two.warnings);
}

#[test]
fn let_without_assignment_only_in_an_existing_record() {
    let (_, m) = body_error("short x\r\nlet TestPing");
    assert!(m.contains("assignment"), "{m}");
    let prior = Prior {
        code: vec![0x1d, 0, 0, 0],
        ..Default::default()
    };
    assert!(!build("short x\r\nlet TestPing", &prior).warnings.is_empty());
}

#[test]
fn comma_after_a_parenthesized_argument_ends_the_arguments() {
    // xNVSE stops at the comma and drops the rest, up to the closing parenthesis
    let c = code("short x\r\nlet x := (TestNum (x) (x), (x))");
    assert_eq!(c, code("short x\r\nlet x := (TestNum (x) (x))"));
}

#[test]
fn reference_for_an_actor_base_parameter_is_its_base() {
    // `SetEssential CraigBooneREF 1`: only the reference's base object is referenced
    let placed = build("TestEssential TestPlaced 1", &Prior::default());
    assert_eq!(placed.refs, vec![RefEntry::Form(ITEM)]);
    assert_eq!(placed.code, code("TestEssential TestItem 1"));
    // any other object parameter keeps the reference
    let give = build("TestGive TestPlaced 1", &Prior::default());
    assert_eq!(give.refs, vec![RefEntry::Form(PLACED)]);
}

#[test]
fn dot_with_no_reference_is_the_bare_command() {
    // `.evp` on a line of its own: no reference prefix
    assert_eq!(code(".TestPing"), code("TestPing"));
}

#[test]
fn star_ends_a_commands_arguments() {
    // the GECK stops at the `*` and drops the rest
    assert_eq!(code("TestGive TestItem 3 * 4"), code("TestGive TestItem 3"));
    assert_eq!(code("ShowMessage TestMsg *"), code("ShowMessage TestMsg"));
}

#[test]
fn quoted_editor_id_before_a_dot_is_the_form() {
    assert_eq!(code("\"TestItem\".TestPing"), code("TestItem.TestPing"));
}

fn compile_error(body: &str) -> String {
    let source = format!(
        "scn TestScript
begin GameMode
{body}
end
"
    );
    compile(&source, &Mock::new(), &Prior::default())
        .err()
        .unwrap_or_else(|| panic!("{body} compiled"))
        .message
}

#[test]
fn form_of_the_wrong_type_is_refused() {
    assert_eq!(
        compile_error("TestSetEssential TestMisc 1"),
        "wrong object type: TestMisc is a miscellaneous item (MISC), not valid for parameter 1 (Actor Base) of TestSetEssential"
    );
    // a placed reference stands for its base, which is checked
    assert_eq!(
        compile_error("TestSetEssential TestMiscRef 1"),
        "wrong object type: TestMiscRef's base is a miscellaneous item (MISC), not valid for parameter 1 (Actor Base) of TestSetEssential"
    );
    assert_eq!(
        compile_error("TestAddItem TestNpc 1"),
        "wrong object type: TestNpc is an NPC (NPC_), not valid for parameter 1 (ObjectID) of TestAddItem"
    );
    // a FormID in hex is checked like the EditorID
    assert!(compile_error("TestSetEssential 01000810 1").contains("is a miscellaneous item (MISC)"));
    // a hex FormID names what it resolved to and the file that holds it
    assert_eq!(
        compile_error("TestAddItem 01000813 1"),
        "wrong object type: 01000813 is a placed reference (REFR) SomeRef from Some.esm, not valid for parameter 1 (ObjectID) of TestAddItem"
    );
}

#[test]
fn form_of_the_right_type_is_accepted() {
    code("TestSetEssential TestNpc 1");
    code("TestAddItem TestMisc 1");
}

#[test]
fn actor_base_parameter_takes_a_placed_actor_or_the_player() {
    let placed = build("TestSetEssential TestActor 1", &Prior::default());
    assert_eq!(placed.refs, vec![RefEntry::Form(T_NPC)]);
    // the player is a hardcoded ACHR whose base is the player NPC_
    code("TestSetEssential player 1");
    code("TestSetEssential PlayerREF 1");
}

#[test]
fn ref_variables_are_not_checked() {
    code(
        "ref r
set r to TestMisc
TestSetEssential r 1",
    );
}

#[test]
fn unknown_parameter_types_and_expression_parsing_accept_any_form() {
    code("TestOdd TestMisc");
    code("TestOdd TestActor");
    // xNVSE's expression parser checks only that it is a form
    code("TestExprBase TestMisc");
    // its default parser (an nvse command) is the GECK's, which checks the type
    assert!(compile_error("TestPluginBase TestMisc").starts_with("wrong object type:"));
    code("TestPluginBase TestNpc");
    // an inline expression is not checked
    code("TestPluginBase (TestMisc)");
    // a form with no known record type passes too
    code("TestSetEssential TestItem 1");
}

// Checks for new scripts: the GECK refuses these, so geckcmp does too.

/// Compile a whole script (lines joined with CRLF).
fn script_of(lines: &[&str]) -> Result<Compiled, geckcmp_compiler::Error> {
    compile(&lines.join("\r\n"), &Mock::new(), &Prior::default())
}

/// The error compiling `lines`: (line, message).
fn error_of(lines: &[&str]) -> (usize, String) {
    match script_of(lines) {
        Ok(_) => panic!("compiled: {lines:?}"),
        Err(e) => (e.line, e.message),
    }
}

/// The error compiling `body` in a GameMode block (it starts on line 3).
fn body_error(body: &str) -> (usize, String) {
    let source = format!("scn TestScript\r\nbegin GameMode\r\n{body}\r\nend\r\n");
    match compile(&source, &Mock::new(), &Prior::default()) {
        Ok(_) => panic!("compiled: {body}"),
        Err(e) => (e.line, e.message),
    }
}

#[test]
fn begin_needs_an_end() {
    let (line, m) = error_of(&["scn T", "begin GameMode", "TestPing"]);
    assert_eq!(
        (line, m.as_str()),
        (2, "Begin without matching end starting on line 2.")
    );
    assert!(script_of(&["scn T", "begin GameMode", "TestPing", "end"]).is_ok());
}

#[test]
fn commands_go_inside_a_block() {
    let (line, m) = error_of(&["scn T", "TestPing", "begin GameMode", "end"]);
    assert_eq!(line, 2);
    assert_eq!(m, "All script commands must be inside a begin/end block.");
    // declarations may stand outside one
    assert!(script_of(&["scn T", "short x", "ref r", "begin GameMode", "end"]).is_ok());
}

#[test]
fn result_scripts_have_no_scn_or_blocks() {
    let opts = Options {
        result_script: true,
    };
    let out = compile_with(
        "TestPing\r\nTestGive TestItem 1",
        &Mock::new(),
        &Prior::default(),
        &opts,
    );
    assert!(out.is_ok(), "{:?}", out.err());
    // as a script record, the same text is refused
    assert!(script_of(&["TestPing"]).is_err());
}

#[test]
fn blocks_do_not_nest() {
    let (line, m) = error_of(&["scn T", "begin GameMode", "begin GameMode", "end", "end"]);
    assert_eq!(
        (line, m.as_str()),
        (3, "Nested begin/end blocks are not allowed.")
    );
}

#[test]
fn an_if_closes_in_its_block() {
    let (line, m) = body_error("if 1\r\nTestPing");
    assert_eq!(line, 5, "{m}");
    assert_eq!(m, "Mismatched if/else/endif block starting on line 3.");
    assert!(!code("if 1\r\nTestPing\r\nendif").is_empty());
    // the GECK compiles a stray endif, and an else or elseif after an else
    assert!(!code("TestPing\r\nendif").is_empty());
    assert!(!code("if 1\r\nelse\r\nelseif 2\r\nelse\r\nendif").is_empty());
}

#[test]
fn loops_close_after_their_ifs() {
    let (line, m) = body_error("while 1\r\nif 1\r\nloop\r\nendif");
    assert_eq!(
        (line, m.as_str()),
        (5, "Mismatched if/else/endif block starting on line 4.")
    );
    let (line, m) = body_error("while 1\r\nTestPing");
    assert_eq!(line, 5, "{m}");
    assert_eq!(m, "while without matching loop starting on line 3.");
    assert!(!code("while 1\r\nif 1\r\nendif\r\nloop").is_empty());
}

#[test]
fn scripts_start_with_one_scn() {
    let needs = "You need to start scripts with \"scriptname ScriptName\".";
    assert_eq!(error_of(&["short x", "scn T"]), (1, needs.to_string()));
    assert_eq!(error_of(&["; just a comment"]), (1, needs.to_string()));
    let (line, m) = error_of(&["scn T", "scn U"]);
    assert_eq!(line, 2);
    assert!(m.contains("only one"), "{m}");
}

#[test]
fn required_arguments_are_counted_past_format_variables() {
    // the format string has no variables, so the second argument is the required one
    assert!(!code("TestFmt \"abc\" 5").is_empty());
    let (_, m) = body_error("TestFmt \"abc\"");
    assert_eq!(m, "missing parameter stringVar of TestFmt");
}

#[test]
fn required_arguments_are_given() {
    let (line, m) = body_error("TestGive TestItem");
    assert_eq!(line, 3);
    assert_eq!(m, "missing parameter 2 of TestGive");
    // inside an expression too
    let (_, m) = body_error("if TestNum 1 == 0\r\nendif");
    assert_eq!(m, "missing parameter 2 of TestNum");
    // and a block's
    let (line, m) = error_of(&["scn T", "begin OnTest", "end"]);
    assert_eq!(
        (line, m.as_str()),
        (2, "missing parameter ObjectRef of OnTest")
    );
    assert!(script_of(&["scn T", "begin OnTest TestMiscRef", "end"]).is_ok());
    assert!(!code("TestGive TestItem 1").is_empty());
}

#[test]
fn quests_and_numbers_are_not_references() {
    let (_, m) = body_error("TestQuestOnly.TestPing");
    assert_eq!(m, "Syntax error. Functions may not be called on quests.");
    let (_, m) = body_error("short x\r\nx.TestPing");
    assert!(m.starts_with("Invalid reference 'x'"), "{m}");
    let (_, m) = body_error("float f\r\nTestOdd f");
    assert!(m.starts_with("Invalid reference 'f'"), "{m}");
    assert!(!code("ref r\r\nr.TestPing\r\nTestOdd r\r\nTestMiscRef.TestPing").is_empty());
}

#[test]
fn references_in_scripts_are_persistent() {
    let (_, m) = body_error("TestTempRef.TestPing");
    assert_eq!(
        m,
        "Non-persistent reference 'TestTempRef' cannot be used in a script."
    );
    let (_, m) = body_error("TestOdd TestTempRef");
    assert!(m.starts_with("Non-persistent"), "{m}");
    // a result script may name one, as a shipped one does
    let opts = Options {
        result_script: true,
    };
    assert!(compile_with(
        "TestTempRef.TestPing",
        &Mock::new(),
        &Prior::default(),
        &opts
    )
    .is_ok());
}

#[test]
fn axis_is_x_y_or_z() {
    assert!(!code("TestGetPos z").is_empty());
    let (_, m) = body_error("TestGetPos Wed");
    assert_eq!(m, "Axis (X,Y,Z) required for parameter Axis.");
}

#[test]
fn message_time_is_an_integer() {
    assert!(!code("ShowMessage TestMsg 2").is_empty());
    let (_, m) = body_error("ShowMessage TestMsg 2.5");
    assert_eq!(m, "Message time must be an integer.");
}

#[test]
fn a_number_parameter_takes_a_global_not_another_form() {
    assert!(!code("TestNum TestGlobal 1").is_empty());
    let (_, m) = body_error("TestNum TestMisc 1");
    assert!(m.starts_with("TestMisc is not a number or a global"), "{m}");
}

#[test]
fn let_assigns_to_a_variable() {
    assert!(!code("int x\r\nlet x := 5\r\nlet x += 1\r\nx = 2").is_empty());
    assert!(!code("array_var a\r\nlet a[0] := 1\r\nlet TestQuest.iKey := 2").is_empty());
    let (_, m) = body_error("int x\r\nlet x == 5");
    assert_eq!(m, "let needs an assignment (`:=`)");
    let (_, m) = body_error("int x\r\nlet 5 := x");
    assert!(m.starts_with("can't assign to `5`"), "{m}");
}

#[test]
fn unterminated_string_is_an_error() {
    let (line, m) = body_error("TestLookup \"abc");
    assert_eq!((line, m.as_str()), (3, "Syntax Error. Mismatched quotes."));
}

#[test]
fn quoted_parenthesis_is_text() {
    let c = code("TestLookup \"(\"\r\nTestPing");
    assert!(has(&c, &[1, 0, b'(']), "{c:02x?}");
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let deep = format!(
        "short x\r\nset x to {}1{}",
        "(".repeat(20_000),
        ")".repeat(20_000)
    );
    let (_, m) = body_error(&deep);
    assert_eq!(m, "expression nested too deeply");
    let (_, m) = body_error(&format!("short x\r\nset x to {}1", "-".repeat(30_000)));
    assert_eq!(m, "expression nested too deeply");
    let (_, m) = body_error(&format!(
        "int x\r\nlet x := {}1{}",
        "(".repeat(20_000),
        ")".repeat(20_000)
    ));
    assert_eq!(m, "expression nested too deeply");
    let fifty = format!("short x\r\nset x to {}1{}", "(".repeat(50), ")".repeat(50));
    assert!(!code(&fifty).is_empty());
}

#[test]
fn errors_in_an_inline_function_name_their_line() {
    // line 3 short, 4 TestRun, 5 TestPing, 6 the bad line
    let (line, m) =
        body_error("short x\r\nTestRun (begin function {}\r\nTestPing\r\nNoSuchCommand\r\nend)");
    assert_eq!(line, 6, "{m}");
    // the lines after it are numbered as before
    let (line, _) = body_error("TestRun (begin function {}\r\nTestPing\r\nend)\r\nNoSuchCommand");
    assert_eq!(line, 6);
}

#[test]
fn player_by_formid() {
    let out = build("TestOdd 14", &Prior::default());
    assert_eq!(out.refs, vec![RefEntry::Form(PLAYER)]);
    assert!(!out.warnings.is_empty());
}

#[test]
fn a_variable_keeps_its_type() {
    let (_, m) = body_error("short x\r\nfloat x");
    assert!(m.contains("already declared"), "{m}");
    // the same type again is what the GECK accepts
    assert!(!code("short x\r\nint x\r\nshort x").is_empty());
}

#[test]
fn leniencies_warn() {
    let warns = |body: &str| build(body, &Prior::default()).warnings;
    assert!(warns("TestGive TestItem 1\r\nref r\r\nr.TestPing").is_empty());
    for body in [
        "TestGive TestItem 1 * 2",
        "short x\r\nset x to x 2",
        ".TestPing",
        "short x\r\nTestRun ({} => x > 0, x > 2)",
        "TestOdd 4240",
    ] {
        let w = warns(body);
        assert_eq!(w.len(), 1, "{body}: {w:?}");
        assert_eq!(w[0].0, if body.contains("\r\n") { 4 } else { 3 }, "{body}");
    }
    let src = "scn T\r\nbegin GameMode Extra\r\nend";
    let out = compile(src, &Mock::new(), &Prior::default()).unwrap();
    assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
}
