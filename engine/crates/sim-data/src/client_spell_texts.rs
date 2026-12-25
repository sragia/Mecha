//! The descriptions of every spell of client 12.2.0, with the numbers and costs behind them, from
//! the file that tools/gen_spell_texts.py writes; the layout is described there.
//!
//! The file is compressed in blocks. A block is unpacked when one of its spells is asked for the
//! first time, and kept.

use std::io::Read;
use std::sync::OnceLock;

static DATA: &[u8] = include_bytes!("../data/client_spell_texts.bin");
const HEADER: usize = 8;
const ENTRY: usize = 8;

/// Values of difficulty 0, without anything that the character changes.
#[derive(Debug)]
pub struct SpellText {
    pub id: u32,
    pub description: Box<str>,
    /// What the tooltip of the active aura says.
    pub aura_description: Box<str>,
    /// Lines of `$name=value`, for `$<name>` in the two texts.
    pub variables: Box<str>,
    /// -1 for a spell that lasts until it is canceled.
    pub duration_ms: i32,
    pub proc_cooldown_ms: u32,
    pub procs_per_minute: f32,
    pub proc_chance: u8,
    pub proc_charges: u16,
    pub stacks: u16,
    pub max_targets: u16,
    pub effects: Box<[SpellEffect]>,
    pub costs: Box<[SpellPowerCost]>,
}

/// A row of the table SpellPower. The amounts are in the units of the table: 15 rage is 150.
#[derive(Clone, Copy, Debug)]
pub struct SpellPowerCost {
    pub spell_id: u32,
    pub power_type: i8,
    pub mana_cost: i32,
    /// A percentage of the base mana.
    pub cost_pct: f32,
    /// A percentage of the maximum power.
    pub cost_max_pct: f32,
    pub cost_per_sec: f32,
    /// The cost counts only with this aura on the player.
    pub required_aura_id: u32,
    pub optional_cost: i32,
}

/// A row of the table SpellEffect.
#[derive(Clone, Copy, Debug)]
pub struct SpellEffect {
    /// Starts at 0; texts count from 1.
    pub index: u8,
    /// `Effect` and, for an effect that applies an aura, `EffectAura`.
    pub kind: u16,
    pub aura: u16,
    pub base: f32,
    pub spell_power: f32,
    pub attack_power: f32,
    /// Multiplier of what `scaling_class` gives at the level of the player or of the item.
    pub scaling: f32,
    pub scaling_class: i8,
    pub variance: f32,
    pub per_resource: f32,
    pub amplitude: f32,
    pub chain_amplitude: f32,
    pub chain_targets: u16,
    pub radius: f32,
    pub max_radius: f32,
    pub period_ms: u32,
    pub misc_value: i32,
}

impl SpellText {
    pub fn effect(&self, index: u8) -> Option<&SpellEffect> {
        self.effects.iter().find(|effect| effect.index == index)
    }
}

/// Spells with a description or a cost, and those that descriptions refer to.
pub fn get(id: u32) -> Option<&'static SpellText> {
    static BLOCKS: OnceLock<Box<[OnceLock<Box<[SpellText]>>]>> = OnceLock::new();
    let count = number(4) as usize;
    let last_spell = |block: usize| number(HEADER + ENTRY * block);
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low.midpoint(high);
        if last_spell(middle) < id {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let blocks = BLOCKS.get_or_init(|| (0..count).map(|_| OnceLock::new()).collect());
    let spells = blocks.get(low)?.get_or_init(|| unpack(low, count));
    let row = spells.binary_search_by_key(&id, |spell| spell.id).ok()?;
    Some(&spells[row])
}

fn number(at: usize) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|place| DATA[at + place]))
}

fn unpack(block: usize, count: usize) -> Box<[SpellText]> {
    let end_of = |block: usize| number(HEADER + ENTRY * block + 4) as usize;
    let start = block.checked_sub(1).map_or(0, end_of);
    let data = &DATA[HEADER + ENTRY * count..][start..end_of(block)];
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .read_to_end(&mut raw)
        .expect("the file of spell texts is whole");
    let mut source = Source(&raw);
    let mut spells = Vec::new();
    while !source.0.is_empty() {
        spells.push(source.spell());
    }
    spells.into()
}

struct Source<'a>(&'a [u8]);

impl Source<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (value, rest) = self.0.split_first_chunk().expect("a whole record");
        self.0 = rest;
        *value
    }

    fn u8(&mut self) -> u8 {
        u8::from_le_bytes(self.take())
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take())
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take())
    }

    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.take())
    }

    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take())
    }

    fn text(&mut self) -> Box<str> {
        let length = self.u32() as usize;
        let (text, rest) = self.0.split_at(length);
        self.0 = rest;
        std::str::from_utf8(text).unwrap_or_default().into()
    }

    fn spell(&mut self) -> SpellText {
        let id = self.u32();
        let duration_ms = self.i32();
        let proc_cooldown_ms = self.u32();
        let procs_per_minute = self.f32();
        let [stacks, proc_charges, max_targets] = std::array::from_fn(|_| self.u16());
        let [proc_chance, effects, costs] = std::array::from_fn(|_| self.u8());
        SpellText {
            id,
            duration_ms,
            proc_cooldown_ms,
            procs_per_minute,
            proc_chance,
            proc_charges,
            stacks,
            max_targets,
            effects: (0..effects).map(|_| self.effect()).collect(),
            costs: (0..costs).map(|_| self.cost(id)).collect(),
            description: self.text(),
            aura_description: self.text(),
            variables: self.text(),
        }
    }

    fn effect(&mut self) -> SpellEffect {
        let [base, spell_power, attack_power, scaling, variance] =
            std::array::from_fn(|_| self.f32());
        let [per_resource, amplitude, chain_amplitude, radius, max_radius] =
            std::array::from_fn(|_| self.f32());
        let (period_ms, misc_value) = (self.u32(), self.i32());
        let [kind, aura, chain_targets] = std::array::from_fn(|_| self.u16());
        SpellEffect {
            scaling_class: self.u8().cast_signed(),
            index: self.u8(),
            kind,
            aura,
            base,
            spell_power,
            attack_power,
            scaling,
            variance,
            per_resource,
            amplitude,
            chain_amplitude,
            chain_targets,
            radius,
            max_radius,
            period_ms,
            misc_value,
        }
    }

    fn cost(&mut self, spell_id: u32) -> SpellPowerCost {
        SpellPowerCost {
            spell_id,
            mana_cost: self.i32(),
            cost_pct: self.f32(),
            cost_max_pct: self.f32(),
            cost_per_sec: self.f32(),
            required_aura_id: self.u32(),
            optional_cost: self.i32(),
            power_type: self.u8().cast_signed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_can_be_read() {
        assert_eq!(&DATA[..4], b"MST1");
        let count = number(4) as usize;
        let mut last = 0;
        for block in 0..count {
            let spells = unpack(block, count);
            assert!(spells.is_sorted_by_key(|spell| spell.id) && spells[0].id > last);
            last = spells.last().expect("a spell").id;
            assert_eq!(last, number(HEADER + ENTRY * block));
        }
    }

    #[test]
    fn a_spell_has_its_text_numbers_and_costs() {
        let flash_heal = get(2061).expect("Flash Heal");
        assert!(flash_heal.description.contains("$s1"));
        let heal = flash_heal.effect(0).expect("the heal");
        assert_eq!((heal.kind, heal.attack_power), (10, 0.0));
        assert!(heal.spell_power > 0.0);
        // One for each specialization that can cast it.
        assert!(flash_heal.costs.len() > 1);
        assert!(
            flash_heal
                .costs
                .iter()
                .all(|cost| cost.power_type == 0 && cost.cost_pct > 0.0)
        );
        let divine_shield = get(642).expect("Divine Shield");
        assert_eq!(divine_shield.duration_ms, 8000);
        assert!(get(0).is_none() && get(u32::MAX).is_none());
    }
}
