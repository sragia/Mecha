//! Every spell and item of client 12.2.0, from the compact tables that
//! tools/gen_client_catalog.py writes; the layout is described there.
//!
//! The rest of the engine holds `&'static` rows. A row is built when it is asked for the
//! first time, and kept: only what an addon uses takes memory.

use crate::items::ItemInfo;
use crate::spells::SpellInfo;
use std::cell::RefCell;
use std::collections::HashMap;

static SPELLS: Table = Table {
    data: include_bytes!("../data/client_spells.bin"),
    record: 32,
    side: 12,
};
static ITEMS: Table = Table {
    data: include_bytes!("../data/client_items.bin"),
    record: 60,
    side: 40,
};

const HEADER: usize = 16;
const STAT_SLOTS: usize = 10;
/// SpellRange.Flags.
const MELEE: u32 = 1;
const CHANNELED: u8 = 16;

thread_local! {
    static SPELL_ROWS: RefCell<HashMap<u32, &'static SpellInfo>> = RefCell::default();
    static ITEM_ROWS: RefCell<HashMap<u32, &'static ItemInfo>> = RefCell::default();
}

/// Times without haste, and the range towards an enemy in yards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpellTimes {
    pub cast_ms: u32,
    /// Length of the channel, 0 for other spells.
    pub channel_ms: u32,
    pub cooldown_ms: u32,
    pub global_cooldown_ms: u32,
    pub range: (f32, f32),
    pub melee: bool,
}

/// What a spell can be cast on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpellUse {
    pub on_enemies: bool,
    /// Also on the player.
    pub on_friends: bool,
    /// Only with an enemy as the target.
    pub needs_enemy: bool,
    /// On a friend as the target, or else on the player.
    pub needs_friend: bool,
}

/// What the client knows about an item before the rest of its data is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemKind {
    pub class: u8,
    pub subclass: u8,
    pub inventory_type: u8,
    pub icon_file_data_id: u32,
}

pub fn spell(id: u32) -> Option<&'static SpellInfo> {
    row(&SPELL_ROWS, id, || {
        let at = SPELLS.find(id)?;
        let has_details = SPELLS.byte(at + 30) == 1;
        Some(SpellInfo {
            name: SPELLS.text(at),
            subtext: SPELLS.text(at + 4),
            icon_file_data_id: SPELLS.number(at + 8),
            school_mask: SPELLS.byte(at + 26).into(),
            implicit_target: SPELLS.byte(at + 27),
            attributes_9: has_details.then(|| SPELLS.number(at + 12)),
        })
    })
}

pub fn spell_times(id: u32) -> Option<SpellTimes> {
    let at = SPELLS.find(id)?;
    let range = SPELLS.side_row(SPELLS.short(at + 28));
    let yards = |place| f32::from_bits(SPELLS.number(range + place));
    let channeled = SPELLS.byte(at + 31) & CHANNELED != 0;
    let time = SPELLS.number(at + 16);
    Some(SpellTimes {
        cast_ms: if channeled { 0 } else { time },
        channel_ms: if channeled { time } else { 0 },
        cooldown_ms: SPELLS.number(at + 20),
        global_cooldown_ms: SPELLS.short(at + 24).into(),
        range: (yards(0), yards(4)),
        melee: SPELLS.number(range + 8) & MELEE != 0,
    })
}

pub fn spell_use(id: u32) -> Option<SpellUse> {
    let flags = SPELLS.byte(SPELLS.find(id)? + 31);
    let [on_enemies, on_friends, needs_enemy, needs_friend] =
        std::array::from_fn(|bit| flags & (1 << bit) != 0);
    Some(SpellUse {
        on_enemies,
        on_friends,
        needs_enemy,
        needs_friend,
    })
}

pub fn item(id: u32) -> Option<&'static ItemInfo> {
    row(&ITEM_ROWS, id, || {
        let at = loaded_item(id)?;
        let stats = ITEMS.side_row(ITEMS.short(at + 46));
        let stat = |slot| ITEMS.short(stats + 2 * slot);
        let byte = |place| ITEMS.byte(at + 48 + place);
        Some(ItemInfo {
            name: ITEMS.text(at),
            icon_file_data_id: ITEMS.number(at + 8),
            sell_price: ITEMS.number(at + 12),
            stackable: ITEMS.number(at + 16),
            flags_0: Some(ITEMS.number(at + 20)),
            flags_1: Some(ITEMS.number(at + 24)),
            flags_3: Some(ITEMS.number(at + 28)),
            artifact_id: ITEMS.number(at + 32),
            gem_properties: ITEMS.number(at + 36),
            item_level: ITEMS.short(at + 40),
            required_level: ITEMS.short(at + 44),
            item_class: Some(byte(0)),
            item_subclass: Some(byte(1)),
            quality: byte(2),
            inventory_type: byte(3),
            bonding: byte(4),
            expansion_id: byte(5),
            socket_types: [byte(6), byte(7), byte(8)],
            stat_percent_editor: std::array::from_fn(stat),
            stat_modifier_bonus_stat: std::array::from_fn(|slot| {
                stat(STAT_SLOTS + slot).cast_signed()
            }),
        })
    })
}

/// Also for items whose name and level the client does not have.
pub fn item_kind(id: u32) -> Option<ItemKind> {
    let at = ITEMS.find(id)?;
    Some(ItemKind {
        class: ITEMS.byte(at + 48),
        subclass: ITEMS.byte(at + 49),
        inventory_type: ITEMS.byte(at + 51),
        icon_file_data_id: ITEMS.number(at + 8),
    })
}

/// The text in quotation marks at the end of an item's tooltip.
pub fn item_description(id: u32) -> Option<&'static str> {
    Some(ITEMS.text(loaded_item(id)? + 4))
}

/// Level in the item table. Items from before 12.0 are shown with a lower one, but the
/// bonus IDs of a link start from this.
pub fn table_item_level(id: u32) -> Option<u16> {
    Some(ITEMS.short(loaded_item(id)? + 42))
}

/// An item that was asked for by its number before: the client finds no others by name.
pub fn known_item_named(name: &str) -> Option<u32> {
    ITEM_ROWS.with_borrow(|rows| {
        rows.iter()
            .filter(|(_, item)| item.name.eq_ignore_ascii_case(name))
            .map(|(id, _)| *id)
            .min()
    })
}

fn loaded_item(id: u32) -> Option<usize> {
    ITEMS.find(id).filter(|at| ITEMS.byte(at + 57) == 1)
}

fn row<T>(
    rows: &'static std::thread::LocalKey<RefCell<HashMap<u32, &'static T>>>,
    id: u32,
    build: impl FnOnce() -> Option<T>,
) -> Option<&'static T> {
    if let Some(row) = rows.with_borrow(|rows| rows.get(&id).copied()) {
        return Some(row);
    }
    let row: &'static T = Box::leak(Box::new(build()?));
    rows.with_borrow_mut(|rows| rows.insert(id, row));
    Some(row)
}

struct Table {
    data: &'static [u8],
    record: usize,
    side: usize,
}

impl Table {
    fn rows(&self) -> usize {
        self.number(4) as usize
    }

    /// Place of the record.
    fn find(&self, id: u32) -> Option<usize> {
        let (mut low, mut high) = (0, self.rows());
        while low < high {
            let middle = low.midpoint(high);
            match self.number(HEADER + 4 * middle).cmp(&id) {
                std::cmp::Ordering::Equal => return Some(self.records() + self.record * middle),
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        None
    }

    fn records(&self) -> usize {
        HEADER + 4 * self.rows()
    }

    fn side_row(&self, row: u16) -> usize {
        self.records() + self.record * self.rows() + self.side * usize::from(row)
    }

    /// The text whose place is written at `at`.
    fn text(&self, at: usize) -> &'static str {
        let texts = self.data.len() - self.number(12) as usize;
        let text = &self.data[texts + self.number(at) as usize..];
        let end = text.iter().position(|byte| *byte == 0).unwrap_or(0);
        std::str::from_utf8(&text[..end]).unwrap_or_default()
    }

    fn number(&self, at: usize) -> u32 {
        let [a, b, c, d] = std::array::from_fn(|place| self.data[at + place]);
        u32::from_le_bytes([a, b, c, d])
    }

    fn short(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.data[at], self.data[at + 1]])
    }

    fn byte(&self, at: usize) -> u8 {
        self.data[at]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(table: &'static Table) -> impl Iterator<Item = u32> {
        (0..table.rows()).map(|row| table.number(HEADER + 4 * row))
    }

    #[test]
    fn the_files_have_the_layout_that_is_read_here() {
        for (table, magic) in [(&SPELLS, b"MSP1"), (&ITEMS, b"MIT1")] {
            assert_eq!(&table.data[..4], magic);
            let side_rows = u16::try_from(table.number(8)).expect("rows of the side table");
            let texts = table.side_row(side_rows);
            assert_eq!(table.data.len(), texts + table.number(12) as usize);
            assert!(ids(table).is_sorted());
        }
    }

    #[test]
    fn spells_have_their_names_pictures_and_times() {
        let flash_heal = spell(2061).expect("Flash Heal");
        assert_eq!(flash_heal.name, "Flash Heal");
        assert_eq!(flash_heal.school_mask, 2);
        let times = spell_times(2061).expect("Flash Heal");
        assert_eq!(
            (times.cast_ms, times.range, times.melee),
            (1500, (0.0, 40.0), false)
        );
        assert!(spell(47540).is_some_and(|penance| penance.icon_file_data_id != 136243));
        assert!(spell(0).is_none() && spell(u32::MAX).is_none());
    }

    #[test]
    fn spells_know_what_they_can_be_cast_on() {
        let uses = |id| spell_use(id).map(|spell| (spell.on_enemies, spell.on_friends));
        let (flash_heal, fireball, penance, divine_shield) = (2061, 133, 47540, 642);
        assert_eq!(uses(flash_heal), Some((false, true)));
        assert_eq!(uses(fireball), Some((true, false)));
        assert_eq!(uses(penance), Some((true, true)));
        assert_eq!(uses(divine_shield), Some((false, true)));
        let needs = |id| spell_use(id).map(|spell| (spell.needs_enemy, spell.needs_friend));
        assert_eq!(needs(flash_heal), Some((false, true)));
        assert_eq!(needs(fireball), Some((true, false)));
        assert_eq!(needs(penance), Some((false, false)));
        let mind_flay = spell_times(15407).expect("Mind Flay");
        assert_eq!((mind_flay.cast_ms, mind_flay.channel_ms), (0, 4500));
    }

    #[test]
    fn items_have_what_get_item_info_returns() {
        let cloth = item(2589).expect("Linen Cloth");
        assert_eq!((cloth.name, cloth.quality), ("Linen Cloth", 1));
        assert_eq!((cloth.item_class, cloth.item_subclass), (Some(7), Some(5)));
        let sword = item(19019).expect("Thunderfury");
        assert_eq!((sword.quality, sword.inventory_type), (5, 13));
        // 29 in the table, before the item level squish of 12.0.
        assert_eq!((sword.item_level, table_item_level(19019)), (13, Some(29)));
        assert!(item(0).is_none() && item(u32::MAX).is_none());
    }

    #[test]
    fn only_items_that_were_seen_are_found_by_name() {
        assert_eq!(known_item_named("Black Lotus"), None);
        item(13468);
        assert_eq!(known_item_named("black lotus"), Some(13468));
    }
}
