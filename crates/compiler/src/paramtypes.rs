//! Which record types a command parameter accepts, by parameter type id (the game's ParamType
//! numbering, which xNVSE and its plugins share). The GECK refuses a form of the wrong type
//! ("Invalid object ... for parameter ..."); geckcmp does the same, but only where the rule is
//! clear. A type id missing here accepts any form: refusing a script the GECK compiles would be
//! worse than letting a wrong form through.

/// What a parameter type accepts.
pub enum Accepts {
    /// Only these record types.
    Only(&'static [&'static [u8; 4]]),
    /// Anything but these record types.
    Not(&'static [&'static [u8; 4]]),
}

/// Placed references: objects, actors, creatures and the projectile kinds.
const REFS: &[&[u8; 4]] = &[
    b"REFR", b"ACHR", b"ACRE", b"PMIS", b"PGRE", b"PBEA", b"PFLA", b"PCBE", b"PARW",
];

/// Every placed record type: what a command can be called on.
pub const PLACED: &[&[u8; 4]] = &[
    b"REFR", b"ACHR", b"ACRE", b"PMIS", b"PGRE", b"PBEA", b"PFLA", b"PCBE", b"PARW", b"PBAR",
    b"PHZD",
];

/// Items that can be in an inventory.
const INVENTORY: &[&[u8; 4]] = &[
    b"ARMO", b"BOOK", b"CLOT", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH",
    b"NOTE", b"COBJ", b"LVLI", b"IMOD", b"CHIP", b"CCRD", b"CMNY",
];

/// Inventory items or a form list of them.
const INVENTORY_OR_LIST: &[&[u8; 4]] = &[
    b"ARMO", b"BOOK", b"CLOT", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH",
    b"NOTE", b"COBJ", b"LVLI", b"IMOD", b"CHIP", b"CCRD", b"CMNY", b"FLST",
];

/// Records that are certainly not a base object: placed references and non-object records.
const NOT_OBJECTS: &[&[u8; 4]] = &[
    b"REFR", b"ACHR", b"ACRE", b"PMIS", b"PGRE", b"PBEA", b"PFLA", b"PCBE", b"PARW", b"CELL",
    b"WRLD", b"QUST", b"DIAL", b"INFO", b"GLOB",
];

/// The rule for a parameter type and a name for it in messages; None accepts any form.
pub fn accepts(type_id: u32) -> Option<(&'static str, Accepts)> {
    use Accepts::*;
    Some(match type_id {
        // an inventory item (GetItemCount, Drop)
        0x03 => ("Object ID", Only(INVENTORY)),
        // any placed reference (Activate, GetDistance)
        0x04 => ("Object Reference", Only(REFS)),
        // a placed actor (StartCombat)
        0x06 => ("Actor", Only(&[b"ACHR", b"ACRE"])),
        // a spell, or a book that teaches one (AddSpell)
        0x07 => ("Spell Item", Only(&[b"SPEL", b"BOOK"])),
        0x09 => ("Cell", Only(&[b"CELL"])),
        // anything with magic effects (Cast)
        0x0B => ("Magic Item", Only(&[b"SPEL", b"ENCH", b"ALCH", b"INGR"])),
        0x0C => ("Sound", Only(&[b"SOUN"])),
        0x0D => ("Topic", Only(&[b"DIAL"])),
        0x0E => ("Quest", Only(&[b"QUST"])),
        0x0F => ("Race", Only(&[b"RACE"])),
        0x10 => ("Class", Only(&[b"CLAS"])),
        0x11 => ("Faction", Only(&[b"FACT"])),
        0x13 => ("Global", Only(&[b"GLOB"])),
        // a furniture object or a list of them (IsCurrentFurnitureObj)
        0x14 => ("Furniture", Only(&[b"FURN", b"FLST"])),
        // a base object (PlaceAtMe): the set is broad, so only clear non-objects are refused
        0x15 => ("Object", Not(NOT_OBJECTS)),
        // a map marker reference (ShowMap); whether its base is the marker isn't checked
        0x18 => ("Map Marker", Only(REFS)),
        // an NPC or creature base (SetEssential); a placed reference was already replaced by
        // its base
        0x19 => ("Actor Base", Only(&[b"NPC_", b"CREA"])),
        // a container reference (RemoveMe); whether its base holds items isn't checked
        0x1A => ("Container", Only(REFS)),
        0x1B => ("Worldspace", Only(&[b"WRLD"])),
        0x1D => ("AI Package", Only(&[b"PACK"])),
        0x1E => ("Combat Style", Only(&[b"CSTY"])),
        0x1F => ("Magic Effect", Only(&[b"MGEF"])),
        0x21 => ("Weather", Only(&[b"WTHR"])),
        0x22 => ("NPC", Only(&[b"NPC_"])),
        // an owner: a faction or an NPC (IsOwner)
        0x23 => ("Owner", Only(&[b"FACT", b"NPC_"])),
        0x24 => ("Effect Shader", Only(&[b"EFSH"])),
        0x25 => ("Form List", Only(&[b"FLST"])),
        0x26 => ("Menu Icon", Only(&[b"MICN"])),
        0x27 => ("Perk", Only(&[b"PERK"])),
        0x28 => ("Note", Only(&[b"NOTE"])),
        0x2A => ("Image Space Modifier", Only(&[b"IMAD"])),
        0x2B => ("Image Space", Only(&[b"IMGS"])),
        0x2F => ("Encounter Zone", Only(&[b"ECZN"])),
        0x30 => ("Idle", Only(&[b"IDLE"])),
        0x31 => ("Message", Only(&[b"MESG"])),
        // an inventory item or a form list (AddItem)
        0x32 => ("Object ID", Only(INVENTORY_OR_LIST)),
        // a music type (PlayMusic)
        0x36 => ("Music", Only(&[b"MUSC"])),
        // an NPC or a leveled NPC list (AddNPCToLeveledList)
        0x38 => ("NPC", Only(&[b"NPC_", b"LVLN"])),
        // a creature or a leveled creature list
        0x39 => ("Creature", Only(&[b"CREA", b"LVLC"])),
        0x3A => ("Leveled NPC", Only(&[b"LVLN"])),
        0x3B => ("Leveled Creature", Only(&[b"LVLC"])),
        0x3C => ("Leveled Item", Only(&[b"LVLI"])),
        0x3E => ("Reputation", Only(&[b"REPU"])),
        0x3F => ("Casino", Only(&[b"CSNO"])),
        0x40 => ("Casino Chip", Only(&[b"CHIP"])),
        0x41 => ("Challenge", Only(&[b"CHAL"])),
        0x42 => ("Caravan Money", Only(&[b"CMNY"])),
        0x43 => ("Caravan Card", Only(&[b"CCRD"])),
        0x44 => ("Caravan Deck", Only(&[b"CDCK"])),
        0x45 => ("Region", Only(&[b"REGN"])),
        // everything else accepts any form: values that aren't forms (0x00-0x02, 0x05, 0x08,
        // 0x0A, 0x12, 0x16, 0x17, 0x1C, 0x20, 0x29, 0x2C, 0x2D, 0x33, 0x34, 0x37), xNVSE's
        // any-form 0x3D, GetIsUsedItem's 0x35 (its rule isn't clear), unused 0x2E, and xNVSE's
        // own types (0x100 and up)
        _ => return None,
    })
}

/// A readable name for a record type, `placed reference (REFR)`; the bare signature when the
/// type isn't in the table.
pub fn describe(sig: &[u8; 4]) -> String {
    let s = String::from_utf8_lossy(sig);
    let name = match sig {
        b"REFR" => "placed reference",
        b"ACHR" => "placed NPC",
        b"ACRE" => "placed creature",
        b"PMIS" | b"PGRE" | b"PBEA" | b"PFLA" | b"PCBE" | b"PARW" => "placed projectile",
        b"ARMO" => "armor",
        b"BOOK" => "book",
        b"CLOT" => "clothing item",
        b"INGR" => "ingredient",
        b"LIGH" => "light",
        b"MISC" => "miscellaneous item",
        b"WEAP" => "weapon",
        b"AMMO" => "ammo",
        b"KEYM" => "key",
        b"ALCH" => "aid item",
        b"NOTE" => "note",
        b"COBJ" => "constructible object",
        b"LVLI" => "leveled item",
        b"LVLN" => "leveled NPC list",
        b"LVLC" => "leveled creature list",
        b"IMOD" => "weapon mod",
        b"CHIP" => "casino chip",
        b"CCRD" => "caravan card",
        b"CMNY" => "caravan money",
        b"CDCK" => "caravan deck",
        b"FLST" => "form list",
        b"CELL" => "cell",
        b"WRLD" => "worldspace",
        b"QUST" => "quest",
        b"DIAL" => "topic",
        b"INFO" => "dialogue response",
        b"GLOB" => "global variable",
        b"SPEL" => "spell",
        b"ENCH" => "enchantment",
        b"SOUN" => "sound",
        b"RACE" => "race",
        b"CLAS" => "class",
        b"FACT" => "faction",
        b"FURN" => "furniture",
        b"NPC_" => "NPC",
        b"CREA" => "creature",
        b"PACK" => "AI package",
        b"MGEF" => "magic effect",
        b"WTHR" => "weather",
        b"PERK" => "perk",
        b"MESG" => "message",
        b"REPU" => "reputation",
        b"CSNO" => "casino",
        b"REGN" => "region",
        b"STAT" => "static",
        b"DOOR" => "door",
        b"CONT" => "container",
        b"ACTI" => "activator",
        b"TERM" => "terminal",
        b"SCPT" => "script",
        _ => return s.into_owned(),
    };
    format!("{name} ({s})")
}

/// "a" or "an" for the text that follows. A name starting with a capital run (`NPC`, `AI`,
/// `REFR`) is spelled out letter by letter, so it takes "an" when the first letter's name starts
/// with a vowel sound.
pub fn article(next: &str) -> &'static str {
    let mut chars = next.chars();
    let first = chars.next().unwrap_or('x');
    let acronym =
        first.is_ascii_uppercase() && chars.next().is_some_and(|c| c.is_ascii_uppercase());
    let an = if acronym {
        "AEFHILMNORSX".contains(first)
    } else {
        "aeiouAEIOU".contains(first)
    };
    if an {
        "an"
    } else {
        "a"
    }
}

impl Accepts {
    pub fn allows(&self, sig: &[u8; 4]) -> bool {
        match self {
            Accepts::Only(sigs) => sigs.contains(&sig),
            Accepts::Not(sigs) => !sigs.contains(&sig),
        }
    }
}
