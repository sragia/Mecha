//! Rot damage: a simulator option (`A_Admin.SetRotDamage`) that keeps health bars moving.
//!
//! Every two seconds of the environment clock the player and the party lose some health, in a
//! fight also the enemies around them. The amounts depend only on the number of the tick, so a
//! run with a manual clock repeats exactly.

use super::globals::admin::{dispatch_health_events, dispatch_member_life_events};
use super::methods::borrow_state_mut;
use super::state::{PartyMember, PlayerState, ROT_DAMAGE_LEVELS};
use rilua::LuaResult;
use rilua::vm::state::LuaState;
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_secs(2);
const RESURRECT_AFTER: Duration = Duration::from_secs(30);
/// The player turns from damage to healing here, and back at `PLAYER_RECOVERED`.
const PLAYER_FLOOR: f64 = 0.05;
const PLAYER_RECOVERED: f64 = 0.95;
const HEAL_FACTOR: f64 = 3.0;
/// Numbers of units for `amount`: the player is 0, then come the group and the enemies.
const FIRST_ENEMY: u64 = 64;

#[derive(Debug, Clone, Copy, Default)]
pub struct RotDamage {
    next_tick: Option<Instant>,
    ticks: u64,
    player_recovers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemberChange {
    Health,
    Life,
}

pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    while let Some((fraction, now)) = take_due_tick(state)? {
        let (player_changed, members, enemies) = {
            let mut sim = borrow_state_mut(state)?;
            let sim = &mut *sim;
            let tick = sim.rot_damage.ticks;
            let player_changed = damage_player(
                &mut sim.player,
                &mut sim.rot_damage.player_recovers,
                fraction,
                tick,
            );
            let members = if sim.party_group_active {
                damage_members(&mut sim.party_members, fraction, tick, now)
            } else {
                Vec::new()
            };
            let enemies = super::world_units::damage(sim, |max, index| {
                amount(max * fraction, tick, FIRST_ENEMY + index)
            });
            (player_changed, members, enemies)
        };
        if player_changed {
            dispatch_health_events(state, "player", false)?;
        }
        for (index, change) in members {
            let unit = {
                let sim = super::methods::borrow_state(state)?;
                super::globals::unit_api::member_unit_token(&sim, index)
            };
            match change {
                MemberChange::Health => dispatch_health_events(state, &unit, false)?,
                MemberChange::Life => dispatch_member_life_events(state, &unit)?,
            }
        }
        for unit in enemies {
            dispatch_health_events(state, &unit, false)?;
        }
    }
    Ok(())
}

/// The damage fraction and time of the next tick, if one is due. A handler may change the
/// level between two ticks.
fn take_due_tick(state: &mut LuaState) -> LuaResult<Option<(f64, Instant)>> {
    let mut sim = borrow_state_mut(state)?;
    let fraction = ROT_DAMAGE_LEVELS
        .get(sim.rot_damage_level)
        .map_or(0.0, |(_, fraction)| *fraction);
    if fraction == 0.0 {
        sim.rot_damage.next_tick = None;
        return Ok(None);
    }
    let now = sim.clock_now();
    let due = *sim.rot_damage.next_tick.get_or_insert(now + INTERVAL);
    if due > now {
        return Ok(None);
    }
    // Only the manual clock catches up: after a pause of the computer nothing piles up.
    let next = due + INTERVAL;
    sim.rot_damage.next_tick = Some(if sim.clock_is_manual() || next > now {
        next
    } else {
        now + INTERVAL
    });
    sim.rot_damage.ticks += 1;
    Ok(Some((fraction, due)))
}

fn damage_player(player: &mut PlayerState, recovers: &mut bool, fraction: f64, tick: u64) -> bool {
    if player.health <= 0 || player.health_max <= 0 {
        return false;
    }
    let max = f64::from(player.health_max);
    let amount = amount(max * fraction, tick, 0);
    let health = f64::from(player.health);
    if *recovers && health >= max * PLAYER_RECOVERED {
        *recovers = false;
    } else if !*recovers && health - amount < max * PLAYER_FLOOR {
        *recovers = true;
    }
    let health = if *recovers {
        (health + amount * HEAL_FACTOR).min(max)
    } else {
        health - amount
    };
    // A player who was set below the floor heals; the damage itself never kills.
    let health = (health as i32).max(1);
    std::mem::replace(&mut player.health, health) != health
}

fn damage_members(
    members: &mut [PartyMember],
    fraction: f64,
    tick: u64,
    now: Instant,
) -> Vec<(usize, MemberChange)> {
    let mut changes = Vec::new();
    for (index, member) in members.iter_mut().enumerate() {
        if let Some(died) = member.dead_since {
            if now.saturating_duration_since(died) >= RESURRECT_AFTER {
                member.health = member.health_max;
                member.dead_since = None;
                changes.push((index, MemberChange::Life));
            }
            continue;
        }
        if !member.connected || member.health <= 0 {
            continue;
        }
        let amount = amount(
            f64::from(member.health_max) * fraction,
            tick,
            index as u64 + 1,
        );
        member.health = (member.health - amount as i32).max(0);
        if member.health == 0 {
            member.dead_since = Some(now);
            changes.push((index, MemberChange::Life));
        } else {
            changes.push((index, MemberChange::Health));
        }
    }
    changes
}

/// Between half of `most` and `most`, at least one point.
pub(crate) fn amount(most: f64, tick: u64, unit: u64) -> f64 {
    // SplitMix64: spreads neighbouring ticks and units over the whole range.
    let mut hash = (tick << 8 | unit).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let share = ((hash ^ (hash >> 31)) >> 11) as f64 / (1u64 << 53) as f64;
    (most * (0.5 + share / 2.0)).round().max(1.0)
}
