//! The client's spell texts with the numbers of its spell tables.
//!
//! A text names a number with a code, such as `$s1` or `${$s1*$d}`, and has parts that only some
//! characters see, such as `$?s12345[...][...]`. The client's own code for them is not public.
//! INFERRED from the 213,000 texts: what the codes mean and how the numbers are written. What
//! talents, items and scaling by item level add to a number is left out.

use super::{SimState, aura_is_active, knows_spell, player_attack_power, retail_effects};
use crate::c_api::spell_affordability::min_cost_points;
use crate::spell_power::get_spell_power;
use sim_data::client_catalog;
use sim_data::client_spell_texts::{self, SpellEffect, SpellText};

/// Texts refer to other texts, a few of them in a circle.
const MAX_DEPTH: u8 = 6;

/// `UnitSex` of a female character.
const FEMALE: i32 = 3;

const SECONDS_PER_MINUTE: f64 = 60.0;
const SECONDS_PER_HOUR: f64 = 3600.0;
const SECONDS_PER_DAY: f64 = 86400.0;

/// The points of mastery that a character has without any rating.
const BASE_MASTERY: f64 = 8.0;

pub(super) fn description(sim: &SimState, spell_id: u32) -> String {
    whole_text(sim, spell_id, |spell| &spell.description, false)
}

/// The description in the data of a tooltip, with the plural escapes of the client.
pub(super) fn tooltip_description(sim: &SimState, spell_id: u32) -> String {
    whole_text(sim, spell_id, |spell| &spell.description, true)
}

/// What the tooltip of the active aura says.
pub(super) fn aura_description(sim: &SimState, spell_id: u32) -> String {
    whole_text(sim, spell_id, |spell| &spell.aura_description, true)
}

fn whole_text(
    sim: &SimState,
    spell_id: u32,
    field: fn(&SpellText) -> &str,
    escapes: bool,
) -> String {
    let Some(spell) = client_spell_texts::get(spell_id) else {
        return String::new();
    };
    let mut reader = Reader::new(sim, spell, 0);
    reader.escapes = escapes;
    let text = reader.render(field(spell));
    // What is left of parts that do not apply is not shown.
    text.trim().to_owned()
}

/// What a code stands for.
enum Value {
    /// An effect's amount. A text shows it without its sign, a calculation keeps it.
    Amount(f64),
    Number(f64),
    /// Seconds; `None` until the spell is canceled.
    Duration(Option<f64>),
    Word(String),
}

impl Value {
    fn number(&self) -> f64 {
        match self {
            Self::Amount(number) | Self::Number(number) => *number,
            Self::Duration(seconds) => seconds.unwrap_or_default(),
            Self::Word(_) => 0.0,
        }
    }

    fn times(self, factor: f64) -> Self {
        match self {
            Self::Amount(number) => Self::Amount(number * factor),
            Self::Number(number) => Self::Number(number * factor),
            other => other,
        }
    }
}

struct Reader<'a> {
    sim: &'a SimState,
    spell: &'static SpellText,
    depth: u8,
    /// The number that `$lpoint:points;` goes by.
    last_number: f64,
    /// A time keeps the client's plural escape, such as `|4hour:hrs;`, instead of one of its words.
    escapes: bool,
}

impl<'a> Reader<'a> {
    fn new(sim: &'a SimState, spell: &'static SpellText, depth: u8) -> Self {
        Self {
            sim,
            spell,
            depth,
            last_number: 0.0,
            escapes: false,
        }
    }

    fn render(&mut self, source: &str) -> String {
        let mut shown = String::with_capacity(source.len());
        let mut rest = source;
        while let Some((before, code)) = rest.split_once('$') {
            shown.push_str(before);
            rest = self.show_code(code, &mut shown).unwrap_or_else(|| {
                shown.push('$');
                code
            });
        }
        shown.push_str(rest);
        shown
    }

    /// Show what the code behind a `$` stands for. Returns the text after it, `None` for no code.
    fn show_code<'t>(&mut self, code: &'t str, shown: &mut String) -> Option<&'t str> {
        if let Some(parts) = code.strip_prefix('?') {
            let (part, rest) = self.choose(parts)?;
            let part = self.render(part);
            shown.push_str(&part);
            return Some(rest);
        }
        if let Some(formula) = code.strip_prefix('{') {
            let (formula, rest) = enclosed(formula, '{', '}')?;
            let number = self.calculate(formula)?;
            let (decimals, rest) = decimals(rest);
            self.last_number = number;
            shown.push_str(&grouped(number, decimals));
            return Some(rest);
        }
        if let Some(name) = code.strip_prefix('<') {
            let (name, rest) = name.split_once('>')?;
            let text = self.show_variable(name)?;
            shown.push_str(&text);
            return Some(rest);
        }
        if let Some(reference) = code.strip_prefix('@') {
            return self.show_reference(reference, shown);
        }
        if let Some((word, rest)) = self.word_form(code) {
            shown.push_str(word);
            return Some(rest);
        }
        if let Some(rest) = code.strip_prefix(['b', 'B'])
            && !rest.starts_with(|sign: char| sign.is_ascii_digit() || sign == 'c')
        {
            shown.push('\n');
            return Some(rest);
        }
        let mut rest = code;
        let value = self.value(&mut rest)?;
        self.last_number = value.number();
        shown.push_str(&written(&value, self.escapes));
        Some(rest)
    }

    /// `$lpoint:points;` goes by the last number, `$ghis:her;` by the character. Some texts have
    /// `$lpoint;points` instead.
    fn word_form<'t>(&self, code: &'t str) -> Option<(&'t str, &'t str)> {
        let kind = code.chars().next()?.to_ascii_lowercase();
        let first_applies = match kind {
            'l' => self.last_number == 1.0,
            'g' => self.sim.player.sex != FEMALE,
            _ => return None,
        };
        let (forms, mut rest) = code[1..].split_once(';')?;
        if forms.contains(['$', '[', ']', '\n']) {
            return None;
        }
        let (first, second) = forms.split_once(':').or_else(|| {
            let (second, after) = letters(rest);
            rest = after;
            (!forms.contains(' ') && !second.is_empty()).then_some((forms, second))
        })?;
        Some((if first_applies { first } else { second }, rest))
    }

    // ── Parts for some characters ───────────────────────────────────

    /// The part that applies of `s1[one]?s2[other][else]`, and the text after them.
    fn choose<'t>(&mut self, source: &'t str) -> Option<(&'t str, &'t str)> {
        let mut rest = source;
        let mut chosen = None;
        let mut holds = self.condition_of_part(&mut rest)?;
        loop {
            let part = bracketed(&mut rest)?;
            if holds && chosen.is_none() {
                chosen = Some(part);
            }
            let mut next = rest;
            if eat(&mut next, "?")
                && let Some(next_holds) = self.condition_of_part(&mut next)
            {
                (holds, rest) = (next_holds, next);
                continue;
            }
            let otherwise = bracketed(&mut rest).unwrap_or_default();
            return Some((chosen.unwrap_or(otherwise), rest));
        }
    }

    /// The condition before a `[`. INFERRED: one that is not known here does not hold.
    fn condition_of_part(&mut self, rest: &mut &str) -> Option<bool> {
        let source = *rest;
        let holds = self.condition(rest);
        *rest = rest.trim_start();
        if holds.is_some() && rest.starts_with('[') {
            return holds;
        }
        let end = source.find('[')?;
        let unknown = source[..end].trim();
        *rest = &source[end..];
        (!unknown.is_empty() && !unknown.contains(char::is_whitespace)).then_some(false)
    }

    fn condition(&mut self, rest: &mut &str) -> Option<bool> {
        let _ = eat(rest, "|");
        let mut holds = self.all_of(rest)?;
        while eat(rest, "|") {
            let _ = eat(rest, "|");
            holds |= self.all_of(rest)?;
        }
        Some(holds)
    }

    fn all_of(&mut self, rest: &mut &str) -> Option<bool> {
        let mut holds = self.single(rest)?;
        while eat(rest, "&") {
            let _ = eat(rest, "&");
            holds &= self.single(rest)?;
        }
        Some(holds)
    }

    fn single(&mut self, rest: &mut &str) -> Option<bool> {
        if eat(rest, "!") {
            return self.single(rest).map(|holds| !holds);
        }
        // Some texts have the question mark twice: `$?c1&$?a12345[...]`.
        if eat(rest, "$?") || eat(rest, "?") {
            return self.single(rest);
        }
        if eat(rest, "(") {
            let holds = self.condition(rest)?;
            return eat(rest, ")").then_some(holds);
        }
        if let Some(holds) = self.predicate(rest) {
            return Some(holds);
        }
        self.compared(rest).map(|number| number != 0.0)
    }

    /// A number, or 1 for a comparison that holds and 0 for another.
    fn compared(&mut self, rest: &mut &str) -> Option<f64> {
        let left = self.sum(rest)?;
        for (sign, compare) in COMPARISONS {
            if eat(rest, sign) {
                return Some(f64::from(u8::from(compare(left, self.sum(rest)?))));
            }
        }
        Some(left)
    }

    /// A letter and a number, such as `a137028`: the character has that aura.
    fn predicate(&self, rest: &mut &str) -> Option<bool> {
        let word = rest.trim_start();
        let (kind, after) = letters(word.strip_prefix('$').unwrap_or(word));
        let (number, after) = digits(after);
        let (_, after) = letters(after);
        if after.trim_start().starts_with(['<', '>', '=', '!']) {
            return None;
        }
        let id = number.parse::<u32>().ok()?;
        let sim = self.sim;
        let holds = match kind.to_ascii_lowercase().as_str() {
            "s" => knows_spell(sim, id),
            "a" => aura_is_active(sim, id),
            "c" => sim.player.active_spec_index == id.cast_signed(),
            // Counted from 0.
            "e" => self.amount(self.spell, id).number() != 0.0,
            "q" => {
                let completed = &sim.quest_log_entries.completed_quest_ids;
                completed.contains(&id.cast_signed())
            }
            "diff" => sim.world.instance_difficulty == id.cast_signed(),
            // Conditions of the server, events of the world, speeds of a mount and others that
            // are not modelled.
            "pc" | "we" | "l" | "j" => false,
            _ => return None,
        };
        *rest = after;
        Some(holds)
    }

    // ── Calculations ────────────────────────────────────────────────

    /// `$s1*2+$max($s2,3)`. What comes after the calculation has no meaning.
    fn calculate(&mut self, formula: &str) -> Option<f64> {
        let mut rest = formula;
        let number = self.sum(&mut rest)?;
        number.is_finite().then_some(number)
    }

    fn sum(&mut self, rest: &mut &str) -> Option<f64> {
        let mut number = self.product(rest)?;
        loop {
            if eat(rest, "+") {
                number += self.product(rest)?;
            } else if eat(rest, "-") {
                number -= self.product(rest)?;
            } else {
                return Some(number);
            }
        }
    }

    fn product(&mut self, rest: &mut &str) -> Option<f64> {
        let mut number = self.factor(rest)?;
        loop {
            if eat(rest, "*") {
                number *= self.factor(rest)?;
            } else if eat(rest, "/") {
                number /= self.factor(rest)?;
            } else if eat(rest, "%") {
                number %= self.factor(rest)?;
            } else {
                return Some(number);
            }
        }
    }

    fn factor(&mut self, rest: &mut &str) -> Option<f64> {
        if eat(rest, "-") {
            return self.factor(rest).map(|number| -number);
        }
        if eat(rest, "+") {
            return self.factor(rest);
        }
        if eat(rest, "(") {
            let number = self.sum(rest)?;
            let _ = eat(rest, ")");
            return Some(number);
        }
        if let Some(number) = literal(rest) {
            return Some(number);
        }
        let mut code = rest.trim_start();
        code = code.strip_prefix('$').unwrap_or(code);
        let number = if let Some(formula) = code.strip_prefix('{') {
            // Eye Beam has a definition whose last bracket is missing.
            let (formula, after) = enclosed(formula, '{', '}').unwrap_or((formula, ""));
            code = decimals(after).1;
            self.calculate(formula)?
        } else if let Some(name) = code.strip_prefix('<') {
            let (name, after) = name.split_once('>')?;
            code = after;
            self.variable(name)?
        } else if let Some(parts) = code.strip_prefix('?') {
            let (part, after) = self.choose(parts)?;
            code = after;
            if part.trim().is_empty() {
                // `$?s1[2]$?s2[3][4]`: the next one says it.
                self.factor(&mut code)?
            } else {
                self.calculate(part)?
            }
        } else if let Some(after) = code.strip_prefix("@versadmg") {
            code = after;
            self.sim.player.stats.versatility_pct() / 100.0
        } else if let Some(after) = stored_number(code) {
            code = after;
            0.0
        } else if let Some(number) = self.function(&mut code) {
            number
        } else {
            self.value(&mut code)?.number()
        };
        *rest = code;
        Some(number)
    }

    /// `max(1,2)`.
    fn function(&mut self, rest: &mut &str) -> Option<f64> {
        let (name, after) = letters(rest);
        let mut after = after.strip_prefix('(')?;
        let mut arguments = vec![self.sum(&mut after)?];
        while eat(&mut after, ",") {
            arguments.push(self.sum(&mut after)?);
        }
        let _ = eat(&mut after, ")");
        let yes = |holds: bool| f64::from(u8::from(holds));
        let number = match (name.to_ascii_lowercase().as_str(), arguments.as_slice()) {
            ("max", [a, b]) => a.max(*b),
            ("min", [a, b]) => a.min(*b),
            ("clamp", [number, low, high]) => number.min(*high).max(*low),
            ("abs", [number]) => number.abs(),
            ("floor", [number]) => number.floor(),
            ("ceil", [number]) => number.ceil(),
            ("round", [number]) => number.round(),
            ("cond", [holds, one, other]) => *if *holds != 0.0 { one } else { other },
            ("gt", [a, b]) => yes(a > b),
            ("gte", [a, b]) => yes(a >= b),
            ("lt", [a, b]) => yes(a < b),
            ("lte", [a, b]) => yes(a <= b),
            ("eq", [a, b]) => yes(a == b),
            _ => return None,
        };
        *rest = after;
        Some(number)
    }

    // ── Names for calculations ──────────────────────────────────────

    /// What the spell's lines of `$name=value` say.
    fn definition(&self, name: &str) -> Option<&'static str> {
        let mut lines = self.spell.variables.lines();
        lines.find_map(|line| {
            let (known, value) = line.split_once('=')?;
            let known = known.trim().trim_start_matches('$');
            (known == name.trim()).then_some(value.trim())
        })
    }

    fn variable(&mut self, name: &str) -> Option<f64> {
        let definition = self.definition(name)?;
        self.deeper(|reader| reader.calculate(definition))
    }

    fn show_variable(&mut self, name: &str) -> Option<String> {
        let definition = self.definition(name)?;
        if definition.starts_with("${") || definition.starts_with("$?") {
            return self.deeper(|reader| Some(reader.render(definition)));
        }
        let number = self.variable(name)?;
        self.last_number = number;
        Some(grouped(number, 0))
    }

    /// Definitions use other definitions.
    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let result = read(self);
        self.depth -= 1;
        result
    }

    // ── Other texts and names ───────────────────────────────────────

    /// `spelldesc12345` and others after `$@`.
    fn show_reference<'t>(&mut self, reference: &'t str, shown: &mut String) -> Option<&'t str> {
        let (kind, after) = letters(reference);
        let kind = &*kind.to_ascii_lowercase();
        if kind == "switch" {
            return self.show_case(after, shown);
        }
        let (number, rest) = digits(after);
        if let Ok(id) = number.parse::<u32>() {
            let text = match kind {
                "spelldesc" | "spelltooltip" => self
                    .other_text(id, |spell| &spell.description)
                    .trim()
                    .to_owned(),
                "spellaura" | "auradesc" => self
                    .other_text(id, |spell| &spell.aura_description)
                    .trim()
                    .to_owned(),
                "spellname" => spell_name(id).to_owned(),
                "spellicon" => icon(id),
                "adataelem" | "cdataelem" => "0".to_owned(),
                _ => return None,
            };
            shown.push_str(&text);
            return Some(rest);
        }
        let sim = self.sim;
        let spec = sim.player_specialization().map_or("", |spec| spec.name);
        match kind {
            "versadmg" => shown.push_str(&trimmed(sim.player.stats.versatility_pct() / 100.0)),
            "auracaster" => shown.push_str(&sim.player.name),
            "lootspec" | "spec" => shown.push_str(spec),
            _ => return None,
        }
        Some(rest)
    }

    fn other_text(&mut self, spell_id: u32, field: fn(&SpellText) -> &str) -> String {
        if self.depth >= MAX_DEPTH {
            return String::new();
        }
        let spell = client_spell_texts::get(spell_id);
        spell.map_or_else(String::new, |spell| {
            let mut reader = Reader::new(self.sim, spell, self.depth + 1);
            reader.escapes = self.escapes;
            reader.render(field(spell))
        })
    }

    /// `<$s1>[for 0][for 1]`.
    fn show_case<'t>(&mut self, source: &'t str, shown: &mut String) -> Option<&'t str> {
        let (mut number, _) = source.strip_prefix('<')?.split_once(">[")?;
        let mut rest = &source[number.len() + 2..];
        let number = self.compared(&mut number)?;
        let mut place = 0.0;
        while let Some(part) = bracketed(&mut rest) {
            if place == number.floor() {
                let part = self.render(part);
                shown.push_str(&part);
            }
            place += 1.0;
        }
        Some(rest)
    }

    // ── Numbers ─────────────────────────────────────────────────────

    /// `[/1000;][spell]letters[effect]`: `$s1`, `$/10;s1`, `$12345d`.
    fn value(&self, rest: &mut &str) -> Option<Value> {
        let mut code = *rest;
        let mut factor = 1.0;
        if let Some(scaled) = code.strip_prefix(['/', '*']) {
            let mut after = scaled;
            let number = literal(&mut after)?;
            factor = if code.starts_with('/') {
                number.recip()
            } else {
                number
            };
            code = after.strip_prefix(';')?;
        }
        let (id, after) = digits(code);
        let (word, behind) = letters(after);
        if id.is_empty()
            && let Some(value) = self.of_character(word)
        {
            *rest = behind;
            return Some(value.times(factor));
        }
        let spell = if id.is_empty() {
            Some(self.spell)
        } else {
            client_spell_texts::get(id.parse().ok()?)
        };
        let (index, behind) = digits(behind);
        let index = index
            .parse::<u32>()
            .map_or(0, |index| index.saturating_sub(1));
        // The client has removed some spells, but not what refers to them.
        let value = spell.map_or(Some(Value::Number(0.0)), |spell| {
            self.of_spell(spell, word, index)
        })?;
        *rest = behind;
        Some(value.times(factor))
    }

    fn of_character(&self, word: &str) -> Option<Value> {
        let player = &self.sim.player;
        let stats = &player.stats;
        let number = match word {
            "SP" | "SPS" | "SPH" | "SPA" | "SPFR" | "SPFI" | "SPN" | "sp" => stats.intellect,
            "AP" | "RAP" | "OAP" | "ap" | "rap" | "oap" => self.attack_power(),
            "STR" => stats.strength,
            "AGI" => stats.agility,
            "STA" => stats.stamina,
            "INT" => stats.intellect,
            "MHP" | "mhp" => f64::from(player.health_max),
            "PL" | "pl" => f64::from(player.level),
            "mas" | "mastery" => self.mastery(),
            "MWS" | "mws" => stats.attack_speed,
            "OWS" | "ows" => stats.offhand_attack_speed.unwrap_or_default(),
            // INFERRED: only whether there is a weapon is known of the other hand.
            "OWB" | "owb" => f64::from(u8::from(retail_effects::has_offhand_weapon(self.sim))),
            // What raises all damage or healing of the character.
            "pctD" | "pctH" => 1.0,
            "pri" => return Some(Value::Word(self.primary_stat().to_owned())),
            "z" => return Some(Value::Word(self.sim.bind_location.clone())),
            _ => return None,
        };
        Some(Value::Number(number))
    }

    fn of_spell(&self, spell: &'static SpellText, word: &str, index: u32) -> Option<Value> {
        let effect = u8::try_from(index)
            .ok()
            .and_then(|index| spell.effect(index));
        let of_effect = |number: fn(&SpellEffect) -> f64| effect.map_or(0.0, number);
        let number = match word {
            "proccooldown" => f64::from(spell.proc_cooldown_ms) / 1000.0,
            "procrppm" => f64::from(spell.procs_per_minute),
            "bc" => of_effect(|effect| f64::from(effect.spell_power)),
            "sw" => return Some(Value::Amount(self.weapon_damage(spell, index))),
            "s" | "S" | "m" | "M" | "w" | "W" => return Some(self.amount(spell, index)),
            "o" | "O" => return Some(Value::Amount(self.total(spell, index))),
            "d" | "D" => {
                let seconds = f64::from(spell.duration_ms) / 1000.0;
                return Some(Value::Duration((spell.duration_ms >= 0).then_some(seconds)));
            }
            "c" | "C" => f64::from(self.cost(spell)),
            "t" | "T" | "p" => period(spell, effect),
            "a" => of_effect(|effect| f64::from(first_of(effect.radius, effect.max_radius))),
            "A" => of_effect(|effect| f64::from(first_of(effect.max_radius, effect.radius))),
            "x" | "X" => of_effect(|effect| f64::from(effect.chain_targets)),
            "e" | "E" => of_effect(|effect| f64::from(effect.amplitude)),
            "f" | "F" => of_effect(|effect| f64::from(effect.chain_amplitude)),
            "b" => of_effect(|effect| f64::from(effect.per_resource)),
            "q" | "Q" => of_effect(|effect| f64::from(effect.misc_value)),
            "n" | "N" => f64::from(spell.proc_charges),
            "h" | "H" => f64::from(spell.proc_chance),
            "u" | "U" => f64::from(spell.stacks),
            "i" | "I" => f64::from(spell.max_targets),
            "r" | "R" => {
                let times = client_catalog::spell_times(spell.id);
                times.map_or(0.0, |times| f64::from(times.range.1))
            }
            _ => return None,
        };
        Some(Value::Number(number))
    }

    /// The amount of an effect. The part that the character adds makes it a whole number.
    fn amount(&self, spell: &'static SpellText, index: u32) -> Value {
        let effect = u8::try_from(index)
            .ok()
            .and_then(|index| spell.effect(index));
        let Some(effect) = effect else {
            return Value::Amount(0.0);
        };
        let base = f64::from(effect.base);
        if spell_name(spell.id).starts_with("Mastery: ") {
            return Value::Amount(base + f64::from(effect.spell_power) * self.mastery());
        }
        let mut added = f64::from(effect.attack_power) * self.attack_power();
        if grows_with_spell_power(effect) {
            added += f64::from(effect.spell_power) * self.sim.player.stats.intellect;
        }
        if added == 0.0 {
            Value::Amount(base)
        } else {
            Value::Amount((base + added).round())
        }
    }

    /// The amount of all ticks.
    fn total(&self, spell: &'static SpellText, index: u32) -> f64 {
        let amount = self.amount(spell, index).number();
        let effect = u8::try_from(index)
            .ok()
            .and_then(|index| spell.effect(index));
        let period = effect.map_or(0, |effect| effect.period_ms);
        let duration = u32::try_from(spell.duration_ms).unwrap_or_default();
        let ticks = duration.checked_div(period).unwrap_or(1);
        amount * f64::from(ticks.max(1))
    }

    /// INFERRED: a share of what the main hand does at each swing.
    fn weapon_damage(&self, spell: &'static SpellText, index: u32) -> f64 {
        const ATTACK_POWER_PER_DAMAGE: f64 = 6.0;
        let swing = self.attack_power() / ATTACK_POWER_PER_DAMAGE;
        let swing = swing * self.sim.player.stats.attack_speed;
        (self.amount(spell, index).number() / 100.0 * swing).round()
    }

    /// Without the optional part, in the units that the interface shows.
    fn cost(&self, spell: &'static SpellText) -> i32 {
        let id = spell.costs.first().map(|cost| cost.spell_id);
        let first = id.and_then(get_spell_power).and_then(<[_]>::first);
        first.map_or(0, |cost| min_cost_points(self.sim, cost))
    }

    fn attack_power(&self) -> f64 {
        let supplied = self.sim.player.effective_attack_power;
        supplied.map_or_else(|| player_attack_power(self.sim), |power| power.main_hand)
    }

    fn mastery(&self) -> f64 {
        BASE_MASTERY + self.sim.player.stats.mastery_pct()
    }

    fn primary_stat(&self) -> &'static str {
        match self
            .sim
            .player_specialization()
            .map(|spec| spec.primary_stat)
        {
            Some(1) => "Strength",
            Some(2) => "Agility",
            _ => "Intellect",
        }
    }
}

/// Seconds between two ticks. INFERRED: where the text names an effect without ticks, as those of
/// Healing Rain and Wake of Ashes do, the one that has them counts.
fn period(spell: &SpellText, effect: Option<&SpellEffect>) -> f64 {
    let named = effect.map_or(0, |effect| effect.period_ms);
    let mut periods = spell.effects.iter().map(|effect| effect.period_ms);
    let millis = if named > 0 {
        named
    } else {
        periods.find(|period| *period > 0).unwrap_or_default()
    };
    f64::from(millis) / 1000.0
}

/// The table has a coefficient for every effect, and a default one where it means nothing.
fn grows_with_spell_power(effect: &SpellEffect) -> bool {
    /// School damage, health leech and heal.
    const EFFECTS: [u16; 3] = [2, 9, 10];
    /// Periodic damage, periodic heal, periodic leech and absorb.
    const AURAS: [u16; 4] = [3, 8, 53, 69];
    const DEFAULTS: [f32; 3] = [0.0, 0.25, 1.0];
    EFFECTS.contains(&effect.kind)
        || AURAS.contains(&effect.aura)
        || !DEFAULTS.contains(&effect.spell_power)
}

fn first_of(one: f32, other: f32) -> f32 {
    if one > 0.0 { one } else { other }
}

fn spell_name(id: u32) -> &'static str {
    crate::spells::get_spell(id).map_or("", |spell| spell.name)
}

/// INFERRED: a picture of the size of the text.
fn icon(spell_id: u32) -> String {
    let spell = crate::spells::get_spell(spell_id);
    spell.map_or_else(String::new, |spell| {
        format!("|T{}:0|t", spell.icon_file_data_id)
    })
}

/// `@adataelem378`, a number that the server keeps for the account or the character. Goes past it.
fn stored_number(code: &str) -> Option<&str> {
    let id = code.strip_prefix("@adataelem");
    id.or_else(|| code.strip_prefix("@cdataelem"))
        .map(|id| digits(id).1)
}

type Compare = fn(f64, f64) -> bool;

/// The longer signs come first.
const COMPARISONS: [(&str, Compare); 7] = [
    (">=", |left, right| left >= right),
    ("<=", |left, right| left <= right),
    ("==", |left, right| left == right),
    ("!=", |left, right| left != right),
    (">", |left, right| left > right),
    ("<", |left, right| left < right),
    ("=", |left, right| left == right),
];

// ── Reading ─────────────────────────────────────────────────────────

/// Go past a sign, with the blanks before it, if it comes next.
fn eat(rest: &mut &str, sign: &str) -> bool {
    let after = rest.trim_start_matches(' ').strip_prefix(sign);
    if let Some(after) = after {
        *rest = after;
    }
    after.is_some()
}

fn split_while(text: &str, belongs: fn(&char) -> bool) -> (&str, &str) {
    let end = text.find(|sign: char| !belongs(&sign));
    text.split_at(end.unwrap_or(text.len()))
}

fn letters(text: &str) -> (&str, &str) {
    split_while(text, char::is_ascii_alphabetic)
}

fn digits(text: &str) -> (&str, &str) {
    split_while(text, char::is_ascii_digit)
}

/// A number that stands in the text: `1`, `0.5` or `.5`.
fn literal(rest: &mut &str) -> Option<f64> {
    let text = rest.trim_start();
    let (number, mut after) = split_while(text, |sign| sign.is_ascii_digit() || *sign == '.');
    let mut number = number;
    // The end of a sentence.
    if let Some(shorter) = number.strip_suffix('.') {
        number = shorter;
        after = &text[shorter.len()..];
    }
    let value = number.parse().ok()?;
    *rest = after;
    Some(value)
}

/// The text up to the bracket that closes, and the text after it. Brackets inside are in pairs.
fn enclosed(text: &str, open: char, close: char) -> Option<(&str, &str)> {
    let mut depth = 1_usize;
    for (place, sign) in text.char_indices() {
        if sign == open {
            depth += 1;
        } else if sign == close {
            depth -= 1;
            if depth == 0 {
                return Some((&text[..place], &text[place + close.len_utf8()..]));
            }
        }
    }
    None
}

fn bracketed<'t>(rest: &mut &'t str) -> Option<&'t str> {
    let text = rest.trim_start_matches(' ').strip_prefix('[')?;
    let (inside, after) = enclosed(text, '[', ']')?;
    *rest = after;
    Some(inside)
}

/// `.1` after a calculation: how many decimals to show.
fn decimals(text: &str) -> (usize, &str) {
    let after = text.strip_prefix('.').unwrap_or_default();
    let (number, rest) = digits(after);
    match number.parse() {
        Ok(count) if number.len() == 1 => (count, rest),
        _ => (0, text),
    }
}

// ── Writing ─────────────────────────────────────────────────────────

fn written(value: &Value, escapes: bool) -> String {
    match value {
        Value::Amount(number) => trimmed(number.abs()),
        Value::Number(number) => trimmed(*number),
        Value::Duration(Some(seconds)) => duration(*seconds, escapes),
        Value::Duration(None) => "until canceled".to_owned(),
        Value::Word(word) => word.clone(),
    }
}

/// `SPELL_DURATION_SEC`, `INT_SPELL_DURATION_SEC` and so on in the client's texts.
fn duration(seconds: f64, escapes: bool) -> String {
    let (number, one, many) = if seconds < SECONDS_PER_MINUTE {
        (seconds, "sec", "sec")
    } else if seconds < SECONDS_PER_HOUR {
        (seconds / SECONDS_PER_MINUTE, "min", "min")
    } else if seconds < SECONDS_PER_DAY {
        (seconds / SECONDS_PER_HOUR, "hour", "hrs")
    } else {
        (seconds / SECONDS_PER_DAY, "day", "days")
    };
    let places = usize::from(number.fract() != 0.0);
    // `sec` and `min` have one form. `|4day:days;` is INFERRED from `SPELL_DURATION_DAYS`.
    let unit = if escapes && one != many {
        format!("|4{one}:{many};")
    } else if number == 1.0 {
        one.to_owned()
    } else {
        many.to_owned()
    };
    format!("{} {unit}", grouped(number, places))
}

/// With the decimals that say something, at most two.
fn trimmed(number: f64) -> String {
    let text = grouped(number, 2);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `1,234.5`. A half is rounded away from 0, which `format!` does not do.
pub(crate) fn grouped(number: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let number = (number * scale).round() / scale;
    let text = format!("{number:.places$}");
    let (whole, fraction) = text.split_at(text.find('.').unwrap_or(text.len()));
    let (sign, whole) = match whole.strip_prefix('-') {
        // No minus for what is rounded to nothing.
        Some(whole) if text.contains(|sign: char| ('1'..='9').contains(&sign)) => ("-", whole),
        Some(whole) => ("", whole),
        None => ("", whole),
    };
    let mut shown = sign.to_owned();
    for (place, digit) in whole.char_indices() {
        if place > 0 && (whole.len() - place).is_multiple_of(3) {
            shown.push(',');
        }
        shown.push(digit);
    }
    shown + fraction
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spell with the text `description` and three effects of 5, -1500 and 0.
    fn spell(description: &str, variables: &str) -> &'static SpellText {
        let effect = |index: u8, base: f32| SpellEffect {
            index,
            kind: 6,
            aura: 0,
            base,
            spell_power: 0.0,
            attack_power: 0.0,
            scaling: 0.0,
            scaling_class: 0,
            variance: 0.0,
            per_resource: 0.0,
            amplitude: 0.0,
            chain_amplitude: 0.5,
            chain_targets: 3,
            radius: 8.0,
            max_radius: 0.0,
            period_ms: 2000,
            misc_value: 0,
        };
        Box::leak(Box::new(SpellText {
            id: 0,
            description: description.into(),
            aura_description: "".into(),
            variables: variables.into(),
            duration_ms: 90_000,
            proc_cooldown_ms: 1500,
            procs_per_minute: 2.0,
            proc_chance: 20,
            proc_charges: 1,
            stacks: 10,
            max_targets: 5,
            effects: [effect(0, 5.0), effect(1, -1500.0), effect(2, 0.0)].into(),
            costs: [].into(),
        }))
    }

    fn sim() -> SimState {
        let mut sim = SimState::default();
        sim.player.active_spec_index = 2;
        sim.player.sex = 2;
        sim.known_spells.insert(100);
        sim
    }

    #[track_caller]
    fn check(cases: &[(&str, &str)]) {
        let sim = sim();
        for (source, expected) in cases {
            let spell = spell(
                source,
                "$twice=${$s1*2}\n$text=$?s100[${1.5}.1][no]\n$bare=$s1*3",
            );
            assert_eq!(
                Reader::new(&sim, spell, 0).render(source),
                *expected,
                "{source}"
            );
        }
    }

    #[test]
    fn codes_stand_for_the_numbers_of_the_spell() {
        check(&[
            ("$s1 and $s2, $s9", "5 and 1,500, 0"),
            ("$d, $t1 sec, $o1 in all", "1.5 min, 2 sec, 225 in all"),
            ("$a1 and $A1 yds, $x1, $f1", "8 and 8 yds, 3, 0.5"),
            ("$u $h% $n $i", "10 20% 1 5"),
            ("$/1000;s2 sec, $*2;s1", "1.5 sec, 10"),
            ("$proccooldown $procrppm", "1.5 2"),
            ("costs $5.", "costs $5."),
            ("$nothing here", "$nothing here"),
        ]);
    }

    #[test]
    fn calculations_keep_the_sign_and_round() {
        check(&[
            ("${$s1*3+1}%", "16%"),
            ("${$s2/-1000}.1 sec.", "1.5 sec."),
            ("${$s2/1000}", "-2"),
            ("${$m1/2}. Then", "3. Then"),
            ("${$max($s1,7)-$min(1,2)}", "6"),
            ("${$cond($gt($s1,4),10,20)*(1+.5)}", "15"),
            ("${$?s100[${2}][${3}]*$s1}", "10"),
            ("$<twice> $<text> $<bare>", "10 1.5 15"),
            ("${$<twice>+$<bare>}", "25"),
            ("${$?s101[1]$?s102[2][3]*2}", "6"),
            ("$<unknown>", "$<unknown>"),
        ]);
    }

    #[test]
    fn parts_are_for_some_characters() {
        check(&[
            ("$?s100[yes][no]", "yes"),
            ("$?s101[yes][no]", "no"),
            ("$?s101[yes]", ""),
            ("$?s101[one]?s100[two][none].", "two."),
            ("$?s101[one]?s102[two][none]", "none"),
            ("$?!s101&(s1|s100)[yes][no]", "yes"),
            ("$?c2[second]?c1[first][]", "second"),
            ("$?$s1>4[many][few]", "many"),
            ("$?$w2<0[less][more]", "less"),
            ("$?s1=5[five][]", "five"),
            ("$?e0[first]$?e2[third]", "first"),
            ("$?s100[in $?s101[a][b] part][]", "in b part"),
            ("$?pc123[condition][none]", "none"),
            ("$?$c2&$?s100[both][one]", "both"),
            ("Is it $?s100[so][not]?", "Is it so?"),
            ("$?(s1&s100)\n[ yes][ no]", " no"),
            ("$?FAC[one][other], $?s1}s2[one]", "other, "),
            ("costs$? [5]", "costs$? [5]"),
            ("$@switch<$s1-4>[zero][one][two]!", "one!"),
            ("$@switch<$@adataelem12==1>[no][yes] $@cdataelem3", "no 0"),
        ]);
    }

    #[test]
    fn words_follow_the_number_and_the_character() {
        check(&[
            ("$s1 $lpoint:points;", "5 points"),
            ("$n $lattack:attacks;", "1 attack"),
            ("$s1 $ltarget;targets at once", "5 targets at once"),
            ("$ghe:she; waits", "he waits"),
            ("One.$b$BTwo.", "One.\n\nTwo."),
        ]);
    }

    #[test]
    fn durations_and_numbers_are_written_like_the_client_does() {
        let seconds = [8.0, 4.5, 90.0, 60.0, 3600.0, 7200.0, 86400.0];
        let durations = seconds.map(|seconds| duration(seconds, false));
        let expected = [
            "8 sec", "4.5 sec", "1.5 min", "1 min", "1 hour", "2 hrs", "1 day",
        ];
        assert_eq!(durations, expected);
        // MEASURED in a tooltip: `for 1 |4hour:hrs;.`
        assert_eq!(duration(3600.0, true), "1 |4hour:hrs;");
        assert_eq!(duration(90.0, true), "1.5 min");
        let numbers = [1234567.0, 999.0, -1000.0, 0.25, 33.299999].map(trimmed);
        assert_eq!(numbers, ["1,234,567", "999", "-1,000", "0.25", "33.3"]);
        assert_eq!(grouped(-0.2, 0), "0");
    }

    #[test]
    fn real_texts_have_no_codes_left() {
        let mut sim = sim();
        sim.player.class_index = 2;
        let shield = description(&sim, 642);
        assert!(shield.contains("for 8 sec"), "{shield}");
        // Eye Beam, Wake of Ashes, Mana Tea and Rupture.
        for id in [198_013, 255_937, 115_869, 1943] {
            let text = description(&sim, id);
            assert!(!text.contains('$'), "{text}");
        }
        sim.player.stats.intellect = 1000.0;
        let heal = description(&sim, 2061);
        assert!(!heal.contains('$') && heal.contains(" for "), "{heal}");
    }
}
