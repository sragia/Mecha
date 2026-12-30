//! Chat lines of players, as the server sends them: one `CHAT_MSG_*` event each.
//!
//! The chat frames of the client print a line from its event (`MessageEventHandler` in
//! Blizzard_ChatFrameBase/Mainline/ChatFrameOverrides.lua), with the colour and the ID of its type.
//! An addon with its own chat hears the same event. A line that is only added to `ChatFrame1`
//! has no type there and looks like a print.

use super::channel_verbs;
use super::group_queries::relationships::is_group_leader;
use super::real::player_identity::normalized_realm_name;
use super::unit_misc::existing_guid_for_unit;
use crate::lua_api::SimState;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

struct ChatLine<'a> {
    event: &'a str,
    text: &'a str,
    sender: &'a str,
    guid: &'a str,
    /// The number and the name of its channel.
    channel: Option<(usize, &'a str)>,
}

fn publish(state: &mut LuaState, line: &ChatLine<'_>) -> LuaResult<()> {
    let line_id = {
        let mut sim = borrow_state_mut(state)?;
        sim.last_chat_line_id += 1;
        sim.last_chat_line_id
    };
    // ChatMessageEventParams of ChatInfoDocumentation.lua.
    let mut payload = channel_verbs::local_chat_payload(state);
    payload[0] = create_string(state, line.text);
    payload[1] = create_string(state, line.sender);
    if let Some((number, name)) = line.channel {
        payload[3] = create_string(state, &format!("{number}. {name}"));
        payload[6] = Val::Num(channel_verbs::zone_channel_id(name, number));
        payload[7] = Val::Num(number as f64);
        payload[8] = create_string(state, name);
    }
    payload[10] = Val::Num(line_id.into());
    payload[11] = create_string(state, line.guid);
    super::state_backed_queries::dispatch_event_now(state, line.event, &payload)
}

/// `receive(event, text, name, channel)` for the lines of the simulated players. They are on the
/// realm of the player, who joins the channel with its first line.
pub(crate) fn receive(state: &mut LuaState) -> LuaResult<u32> {
    let event = String::from_stack(state, 1)?;
    let text = String::from_stack(state, 2)?;
    let name = String::from_stack(state, 3)?;
    let channel = Option::<String>::from_stack(state, 4)?;
    let number = match &channel {
        Some(channel) => join(state, channel)?,
        None => 0,
    };
    let sender = format!("{name}-{}", normalized_realm_name(&*borrow_state(state)?));
    let line = ChatLine {
        event: &event,
        text: &text,
        sender: &sender,
        // The simulated players do not exist as units.
        guid: "",
        channel: channel.as_deref().map(|channel| (number, channel)),
    };
    publish(state, &line)?;
    Ok(0)
}

/// The number of the channel. The chat frames read their channels again after a new one.
fn join(state: &mut LuaState, channel: &str) -> LuaResult<usize> {
    let known = borrow_state(state)?.chat_channels.len();
    let number = channel_verbs::join_channel(state, channel, Some(1))?;
    if borrow_state(state)?.chat_channels.len() > known {
        super::state_backed_queries::dispatch_event_now(state, "UPDATE_CHAT_WINDOWS", &[])?;
    }
    Ok(number)
}

/// Shows the player a line that they sent, as the server does. `false` for a type without lines.
///
/// INFERRED: it arrives at once, and also without a group, a guild or a recipient, where the
/// server answers with an error instead.
pub(super) fn echo(
    state: &mut LuaState,
    text: &str,
    chat_type: &str,
    target: &str,
) -> LuaResult<bool> {
    let chat_type = chat_type.to_uppercase();
    let (event, own_name, guid, channel) = {
        let sim = borrow_state(state)?;
        let Some(event) = event_of(&sim, &chat_type) else {
            return Ok(false);
        };
        let channel = (chat_type == "CHANNEL").then(|| channel_of(&sim, target));
        let own_name = format!("{}-{}", sim.player.name, normalized_realm_name(&sim));
        let guid = existing_guid_for_unit(&sim, "player").unwrap_or_default();
        (event, own_name, guid, channel)
    };
    let channel = match &channel {
        Some(Some((number, name))) => Some((*number, name.as_str())),
        // Not in that channel: nobody hears it.
        Some(None) => return Ok(true),
        None => None,
    };
    let whispers = chat_type == "WHISPER";
    let line = ChatLine {
        event,
        text,
        sender: if whispers { target } else { &own_name },
        guid: if whispers { "" } else { &guid },
        channel,
    };
    publish(state, &line)?;
    Ok(true)
}

fn event_of(sim: &SimState, chat_type: &str) -> Option<&'static str> {
    let leads = is_group_leader(sim, "player");
    Some(match chat_type {
        "" | "SAY" => "CHAT_MSG_SAY",
        "YELL" => "CHAT_MSG_YELL",
        "EMOTE" => "CHAT_MSG_EMOTE",
        "PARTY" if leads => "CHAT_MSG_PARTY_LEADER",
        "PARTY" => "CHAT_MSG_PARTY",
        "RAID" if leads => "CHAT_MSG_RAID_LEADER",
        "RAID" => "CHAT_MSG_RAID",
        "RAID_WARNING" => "CHAT_MSG_RAID_WARNING",
        "INSTANCE_CHAT" if leads => "CHAT_MSG_INSTANCE_CHAT_LEADER",
        "INSTANCE_CHAT" => "CHAT_MSG_INSTANCE_CHAT",
        "GUILD" => "CHAT_MSG_GUILD",
        "OFFICER" => "CHAT_MSG_OFFICER",
        "WHISPER" => "CHAT_MSG_WHISPER_INFORM",
        "CHANNEL" => "CHAT_MSG_CHANNEL",
        _ => return None,
    })
}

/// The target of a line to a channel is the number of the channel, as a number or as text.
fn channel_of(sim: &SimState, target: &str) -> Option<(usize, String)> {
    let number = target.parse::<f64>().ok()? as usize;
    let channel = sim.chat_channels.get(number.checked_sub(1)?)?;
    Some((number, channel.name.clone()))
}
