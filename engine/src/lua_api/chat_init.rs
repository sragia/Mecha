//! Chat frame initialization — simulator features, not workarounds.
//!
//! Shows ChatFrame1 and sends the chat lines of simulated players, for a realistic UI.
//! The vendor files and Edit Mode own its layout.
//!
use super::WowLuaEnv;

// Wrath's native startup shows and links its own chat frame.
const PRESERVE_NATIVE_CHAT_LAYOUT: bool = cfg!(feature = "client-wrath");

/// Show ChatFrame1 and set DEFAULT_CHAT_FRAME after addon loading.
pub fn show_chat_frame(env: &WowLuaEnv) {
    activate_chat_frame(env);
    start_fake_chat(env);
}

/// Prepare the real Blizzard chat frame before third-party addons run.
pub fn prepare_for_third_party_addons(env: &WowLuaEnv) {
    activate_chat_frame(env);
}

fn activate_chat_frame(env: &WowLuaEnv) {
    if PRESERVE_NATIVE_CHAT_LAYOUT {
        return;
    }
    // Blizzard_DeprecatedChatInfo of 12.2 has the global function, if it is there at all.
    let replaces_global = !crate::client_profile::is_active_retail_12_2_0();
    let _ = env.exec(&format!(
        "local replacesGlobal = {replaces_global}\n{SHOW_CHAT_FRAME_LUA}"
    ));
}

fn start_fake_chat(env: &WowLuaEnv) {
    register_fake_chat_data(env);
    schedule_fake_chat_tickers(env);
}

fn register_fake_chat_data(env: &WowLuaEnv) {
    register_fake_chat_messages(env);
    register_fake_chat_names(env);
    #[cfg(all(local_channel_api, not(feature = "client-wrath")))]
    register_chat_line_receiver(env);
}

#[cfg(all(local_channel_api, not(feature = "client-wrath")))]
fn register_chat_line_receiver(env: &WowLuaEnv) {
    use super::methods::table_get;
    use rilua::{LuaApiMut, Val};

    let mut lua = env.rilua_mut();
    let state = lua.state_mut();
    let globals = Val::Table(state.global);
    if let Val::Table(chat) = table_get(state, globals, "_FakeChat") {
        let receive = super::globals::chat_lines::receive;
        let _ = crate::lua_bridge::table_set_rust_fn_static(state, chat, "receive", receive);
    }
}

fn register_fake_chat_messages(env: &WowLuaEnv) {
    let _ = env.exec(FAKE_CHAT_MESSAGES_LUA);
}

fn register_fake_chat_names(env: &WowLuaEnv) {
    let _ = env.exec(
        r#"
        if not _FakeChat then return end
        _FakeChat.names.general = {"Thunderfury", "Moonwhisper", "Stabbymcstab", "Healbot", "Tanklord"}
        _FakeChat.names.trade = {"Goldmaker", "Craftypants", "Auctioneer", "Bankalt"}
        _FakeChat.names.say = {"Legolas", "Arthasdklol", "Pwnstar", "Noobslayer"}
        _FakeChat.names.guild = {"Valorheart", "Shieldmaiden", "Firestorm", "Arcanewing"}
        _FakeChat.idx = {general = 1, trade = 1, say = 1, guild = 1}
        function _FakeChat:pick(channel)
            local list = self.msgs[channel]
            local i = self.idx[channel]
            self.idx[channel] = (i % #list) + 1
            return list[i], self.names[channel][math.random(#self.names[channel])]
        end
    "#,
    );
}

fn schedule_fake_chat_tickers(env: &WowLuaEnv) {
    let _ = env.exec(&format!(
        "local ADD_MESSAGE = '{FAKE_CHAT_METHOD}'\n{SCHEDULE_FAKE_CHAT_TICKERS_LUA}"
    ));
}

/// `AddMessage` is a Lua method of the stock mixin, except on Wrath: there it is our own
/// method and writes each message to the terminal.
const FAKE_CHAT_METHOD: &str = if cfg!(feature = "client-wrath") {
    "_AddMessageSilent"
} else {
    "AddMessage"
};

const SHOW_CHAT_FRAME_LUA: &str = r#"
    if ChatFrame1 then
        ChatFrame1:Show()
        DEFAULT_CHAT_FRAME = ChatFrame1
        if ChatFrame1EditBox then
            ChatFrame1.editBox = ChatFrame1EditBox
        end
        if type(__wow_send_chat_message) == "function" then
            if replacesGlobal then
                SendChatMessage = __wow_send_chat_message
            end
            if type(C_ChatInfo) == "table" then
                C_ChatInfo.SendChatMessage = __wow_send_chat_message
            end
        end
    end
"#;

const FAKE_CHAT_MESSAGES_LUA: &str = r#"
    if not ChatFrame1 then return end
    _FakeChat = { msgs = {}, names = {}, idx = {} }
    _FakeChat.msgs.general = {
        "Anyone know where the portal trainer is?",
        "LFM Deadmines, need healer",
        "WTS [Copper Bar] x20, 5g each",
        "How do I get to Ironforge from here?",
        "Is the Darkmoon Faire up this week?",
        "Just hit level 60!",
        "What's the fastest way to level cooking?",
        "Any good guilds recruiting?",
    }
    _FakeChat.msgs.trade = {
        "WTS [Enchant Weapon - Crusader] your mats + 10g tip",
        "WTB [Large Brilliant Shard] x5, paying 3g each",
        "LF Blacksmith to craft [Arcanite Reaper], have mats",
        "WTS [Flask of the Titans] 45g, cheap!",
        "WTB [Righteous Orb] x2, PST with price",
        "Selling port to Dalaran, 1g",
    }
    _FakeChat.msgs.say = {
        "Anyone else lagging?", "Thanks for the group!",
        "Where did that quest NPC go?",
        "I think I took a wrong turn somewhere",
        "Wow, this place is huge", "Can someone help with this elite?",
    }
    _FakeChat.msgs.guild = {
        "Hey everyone!", "Anyone up for a dungeon run?",
        "Grats on the new gear!", "Guild bank has some free enchanting mats",
        "Raid signup is up on the calendar",
        "I just finished the attunement quest chain",
    }
"#;

const SCHEDULE_FAKE_CHAT_TICKERS_LUA: &str = r#"
    if not _FakeChat then return end
    local fc = _FakeChat
    local function every(delay, post)
        C_Timer.After(delay, function() C_Timer.NewTicker(40, post) end)
    end
    -- The lines arrive as events, for the chat frames and for addons.
    if fc.receive then
        local function line(event, kind, channel)
            return function()
                local msg, name = fc:pick(kind)
                fc.receive(event, msg, name, channel)
            end
        end
        every(0, line("CHAT_MSG_CHANNEL", "general", "General"))
        every(5, line("CHAT_MSG_CHANNEL", "trade", "Trade"))
        every(10, line("CHAT_MSG_SAY", "say"))
        every(15, line("CHAT_MSG_GUILD", "guild"))
        return
    end
    local function timestamp()
        local fmt = GetCVar and GetCVar("showTimestamps")
        if fmt and fmt ~= "" and fmt ~= "none" then
            return date(fmt, time())
        end
        return ""
    end
    local function post(channel, prefix, r, g, b)
        local msg, name = fc:pick(channel)
        ChatFrame1[ADD_MESSAGE](ChatFrame1, timestamp() .. prefix ..
            "|Hplayer:" .. name .. "|h[" .. name .. "]|h: " .. msg,
            r, g, b)
    end
    every(0, function()
        post("general", "|Hchannel:General|h[1. General]|h ", 1.0, 0.75, 0.5)
    end)
    every(5, function()
        post("trade", "|Hchannel:Trade|h[2. Trade]|h ", 1.0, 0.75, 0.5)
    end)
    every(10, function()
        local msg, name = fc:pick("say")
        ChatFrame1[ADD_MESSAGE](ChatFrame1,
            timestamp() .. "|Hplayer:" .. name .. "|h[" .. name .. "]|h says: " .. msg,
            1.0, 1.0, 1.0)
    end)
    every(15, function()
        post("guild", "|Hchannel:Guild|h[Guild]|h ", 0.25, 1.0, 0.25)
    end)
"#;
