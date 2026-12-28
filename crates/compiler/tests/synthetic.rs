//! Synthetic tests: made-up commands, forms and opcodes, so nothing from the game is needed.

use geckcmp_compiler::env::{Env, Form, FormKind};
use geckcmp_compiler::{compile, Compiled, Prior, RefEntry, Var};
use geckcmp_tables::{Command, Param, ParseKind};
use std::collections::HashMap;

const PLAYER: u32 = 0x14;
const ITEM: u32 = 0x0100_0800;
const MSG: u32 = 0x0100_0801;
const FUNC: u32 = 0x0100_0802;

const OP_GIVE: u16 = 0x1200;
const OP_PING: u16 = 0x1201;
const OP_STAT: u16 = 0x1202;
const OP_MSG: u16 = 0x1203;
const OP_LOOKUP: u16 = 0x1204;
// xNVSE opcodes, as in its command table
const OP_WHILE: u16 = 0x153B;
const OP_LOOP: u16 = 0x153C;
const OP_CONTINUE: u16 = 0x153E;
const OP_BREAK: u16 = 0x153F;
const OP_CALL: u16 = 0x1545;

/// A misc-stat parameter (type 0x29), named by a quoted string.
const MISC_STAT: u32 = 0x29;

fn param(type_id: u32) -> Param {
    Param {
        label: String::new(),
        type_id,
        optional: false,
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
            special("loop", OP_LOOP, "loop"),
            special("continue", OP_CONTINUE, "continue"),
            special("break", OP_BREAK, "continue"),
            special("Call", OP_CALL, "Call"),
        ]);
        let blocks = [
            command("GameMode", 0, vec![], ParseKind::Vanilla),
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
            forms: [("testitem", ITEM), ("testmsg", MSG), ("testfn", FUNC)]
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
            kind: FormKind::Other,
        })
    }

    fn form_by_id(&self, form_id: u32) -> Option<Form> {
        (form_id == PLAYER || self.forms.values().any(|&f| f == form_id)).then_some(Form {
            form_id,
            kind: FormKind::Other,
        })
    }

    fn script_vars(&self, _: u32) -> Option<Vec<Var>> {
        None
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
    assert_eq!(typed.vars, plain.vars);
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
