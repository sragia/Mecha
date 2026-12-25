//! Known spells, spell book, powers and action bars of the player's character, for every
//! specialization of the Retail client. Independent of any addon. Expected values: the client
//! tables of 12.2.0.71601 (data/db2/xptr-12.2.0.71601) and, for a Monk, answers of the client.
#![cfg(feature = "client-retail")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("Failed to create Lua environment");
    env.exec("A_Admin.SetPlayerLevel(90)").unwrap();
    env.exec(HELPERS).unwrap();
    env
}

/// `EachSpec(fn)` becomes every specialization in turn. `Talents()` lists the talents that the
/// active loadout can show: { spell, chosen, node, type, name }. `Count(events, fn)` counts them.
const HELPERS: &str = r#"
    Player = Enum.SpellBookSpellBank.Player
    function EachSpec(fn)
        local count = 0
        for class = 1, 13 do
            A_Admin.SetPlayerClass(class)
            for index = 1, GetNumSpecializations() do
                A_Admin.SetSpec(index)
                fn((C_SpecializationInfo.GetSpecializationInfo(index)))
                count = count + 1
            end
        end
        return count
    end
    function Become(class, index)
        A_Admin.SetPlayerClass(class)
        A_Admin.SetSpec(index)
    end
    function Talents()
        local config = C_ClassTalents.GetActiveConfigID()
        local list = {}
        for _, id in ipairs(C_Traits.GetTreeNodes(C_Traits.GetConfigInfo(config).treeIDs[1])) do
            local node = C_Traits.GetNodeInfo(config, id)
            local is_shown = node.isVisible and (not node.subTreeID or node.subTreeActive)
            local active = node.activeRank > 0 and node.activeEntry and node.activeEntry.entryID
            for _, entry in ipairs(is_shown and node.entryIDs or {}) do
                local definition = C_Traits.GetEntryInfo(config, entry).definitionID
                local spell = definition and C_Traits.GetDefinitionInfo(definition).spellID
                if spell then
                    local name = ('%d %s'):format(spell, C_Spell.GetSpellName(spell))
                    -- A tiered node has all its entries up to the active one.
                    local chosen = entry == active or active and node.type == Enum.TraitNodeType.Tiered
                    list[#list + 1] = { spell = spell, chosen = chosen, node = id, type = node.type, name = name }
                end
            end
        end
        return list
    end
    function Book(line)
        local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
        local items = {}
        for index = info.itemIndexOffset + 1, info.itemIndexOffset + info.numSpellBookItems do
            items[#items + 1] = C_SpellBook.GetSpellBookItemInfo(index, Player)
        end
        return items
    end
    function Count(events, fn)
        local counts = {}
        local frame = CreateFrame('Frame')
        for _, event in ipairs(events) do
            frame:RegisterEvent(event)
            counts[event] = 0
        end
        frame:SetScript('OnEvent', function(_, event) counts[event] = counts[event] + 1 end)
        fn()
        frame:UnregisterAllEvents()
        return counts
    end
    function Action(slot)
        local kind, id = GetActionInfo(slot)
        return kind == 'spell' and id or nil
    end
"#;

#[test]
fn the_chosen_talents_of_every_specialization_are_known_and_no_others() {
    let count: i32 = env()
        .eval(
            r#"
            return EachSpec(function(spec)
                local chosen, count = {}, 0
                for _, talent in ipairs(Talents()) do
                    if talent.chosen then chosen[talent.spell] = true end
                end
                for _, talent in ipairs(Talents()) do
                    local known = C_SpellBook.IsSpellKnown(talent.spell)
                    assert(known == (chosen[talent.spell] or false), spec .. ' ' .. talent.name)
                    if known then count = count + 1 end
                end
                assert(count > 65, spec .. ' has ' .. count .. ' talents')
            end)
            "#,
        )
        .unwrap();
    assert_eq!(count, 40);
}

#[test]
fn a_chosen_active_talent_is_in_the_spell_book() {
    env()
        .exec(
            r#"
            EachSpec(function(spec)
                local count = 0
                for _, talent in ipairs(Talents()) do
                    local id, name = talent.spell, spec .. ' ' .. talent.name
                    local is_replaced = C_SpellBook.FindSpellOverrideByID(id) ~= id
                    if talent.chosen and not C_Spell.IsSpellPassive(id) and not is_replaced then
                        local slot, bank = C_SpellBook.FindSpellBookSlotForSpell(id)
                        assert(slot and bank == Player, name .. ' has no slot')
                        local item = C_SpellBook.GetSpellBookItemInfo(slot, bank)
                        assert(item.spellID == id and item.name == C_Spell.GetSpellName(id), name)
                        assert(item.itemType == Enum.SpellBookItemType.Spell, name)
                        assert(not item.isPassive and not item.isOffSpec and item.iconID, name)
                        assert(item.skillLineIndex == 2 or item.skillLineIndex == 3, name)
                        assert(C_SpellBook.IsSpellInSpellBook(id, bank, false), name)
                        count = count + 1
                    elseif not talent.chosen then
                        assert(not C_SpellBook.IsSpellInSpellBook(id), name .. ' is in the book')
                    end
                end
                assert(count >= 5, spec .. ' has ' .. count .. ' active talents')
            end)
            "#,
        )
        .unwrap();
}

#[test]
fn a_book_names_its_class_and_specializations_and_no_spell_twice() {
    env()
        .exec(
            r#"
            EachSpec(function(spec)
                local _, name = C_SpecializationInfo.GetSpecializationInfo(GetSpecialization())
                assert(C_SpellBook.GetSpellBookSkillLineInfo(2).name == UnitClass('player'), spec)
                assert(C_SpellBook.GetSpellBookSkillLineInfo(3).name == name, spec)
                assert(not C_SpellBook.GetSpellBookSkillLineInfo(3).offSpecID, spec)
                for line = 4, 2 + GetNumSpecializations() do
                    local info = C_SpellBook.GetSpellBookSkillLineInfo(line)
                    assert(info.offSpecID and info.offSpecID ~= spec, spec .. ' line ' .. line)
                end
                local seen = {}
                for line = 1, 3 do
                    for _, item in ipairs(Book(line)) do
                        local label = ('%d %d %s'):format(spec, item.spellID, item.name)
                        assert(item.name ~= '' and item.iconID, label)
                        assert(not seen[item.spellID], label .. ' twice')
                        assert(item.isPassive == C_Spell.IsSpellPassive(item.spellID), label)
                        seen[item.spellID] = true
                    end
                end
            end)
            "#,
        )
        .unwrap();
}

#[test]
fn the_client_data_says_which_spells_are_passive() {
    env()
        .exec(
            r#"
            Become(10, 3)
            -- Ascension, Windwalker Monk, and a racial of another race
            for _, id in ipairs({ 115396, 137025, 20550 }) do
                assert(C_Spell.IsSpellPassive(id), id)
            end
            for _, id in ipairs({ 113656, 109132, 19750 }) do
                assert(not C_Spell.IsSpellPassive(id), id)
            end
            "#,
        )
        .unwrap();
}

#[test]
fn known_spells_follow_the_applied_talents() {
    env()
        .exec(
            r#"
            Become(10, 3)
            local config = C_ClassTalents.GetActiveConfigID()
            -- An active talent that no other chosen one needs.
            local function Loose()
                for _, talent in ipairs(Talents()) do
                    local is_active = talent.chosen and not C_Spell.IsSpellPassive(talent.spell)
                    local is_single = talent.type == Enum.TraitNodeType.Single
                    if is_active and is_single and C_Traits.RefundRank(config, talent.node) then
                        local needed = false
                        for _, id in ipairs(C_Traits.GetTreeNodes(C_Traits.GetConfigInfo(config).treeIDs[1])) do
                            local node = C_Traits.GetNodeInfo(config, id)
                            needed = needed or node.ranksPurchased > 0 and not node.meetsEdgeRequirements
                        end
                        if not needed then return talent end
                        assert(C_Traits.RollbackConfig(config))
                    end
                end
            end
            local talent = assert(Loose(), 'a talent that nothing depends on')
            local id = talent.spell
            assert(C_SpellBook.IsSpellKnown(id), 'a staged change is not applied yet')
            assert(C_SpellBook.IsSpellInSpellBook(id))

            local function Commit() assert(C_ClassTalents.CommitConfig(), 'commit') end
            assert(Count({ 'SPELLS_CHANGED' }, Commit).SPELLS_CHANGED == 1)
            assert(not C_SpellBook.IsSpellKnown(id), talent.name .. ' is unlearned')
            assert(not C_SpellBook.IsSpellInSpellBook(id))
            assert(not C_SpellBook.FindSpellBookSlotForSpell(id))

            assert(C_Traits.PurchaseRank(config, talent.node), 'buy ' .. talent.name)
            assert(not C_SpellBook.IsSpellKnown(id))
            assert(Count({ 'SPELLS_CHANGED' }, Commit).SPELLS_CHANGED == 1)
            assert(C_SpellBook.IsSpellKnown(id), talent.name .. ' is learned again')
            assert(C_SpellBook.IsSpellInSpellBook(id))
            "#,
        )
        .unwrap();
}

#[test]
fn known_spells_follow_specialization_class_level_and_race() {
    env()
        .exec(
            r#"
            local function Known(id) return C_SpellBook.IsSpellKnown(id) end
            local FISTS, KEG, ROLL, MEND = 113656, 121253, 109132, 136
            Become(10, 3)
            assert(Known(FISTS) and Known(ROLL) and not Known(KEG) and not Known(MEND))
            local counts = Count({ 'SPELLS_CHANGED' }, function() A_Admin.SetSpec(1) end)
            assert(counts.SPELLS_CHANGED == 1, 'one event for the specialization')
            assert(not Known(FISTS) and Known(ROLL) and Known(KEG))
            counts = Count({ 'SPELLS_CHANGED' }, function() A_Admin.SetPlayerClass(3) end)
            assert(counts.SPELLS_CHANGED == 1, 'one event for the class')
            assert(not Known(ROLL) and not Known(KEG) and Known(MEND))

            Become(10, 3)
            A_Admin.SetPlayerLevel(2) -- Roll comes with level 3
            assert(not Known(ROLL) and not C_SpellBook.IsSpellInSpellBook(ROLL))
            local slot = C_SpellBook.FindSpellBookSlotForSpell(ROLL, false, true, true)
            assert(C_SpellBook.GetSpellBookItemType(slot, Player) == Enum.SpellBookItemType.FutureSpell)
            assert(not C_SpellBook.FindSpellBookSlotForSpell(ROLL))
            A_Admin.SetPlayerLevel(90)

            local HEROISM, BLOODLUST = 32182, 2825
            Become(7, 1)
            for race, own in pairs({ [0] = HEROISM, [1] = BLOODLUST }) do
                A_Admin.SetPlayerRace(race)
                assert(Known(HEROISM) == (own == HEROISM) and Known(BLOODLUST) == (own == BLOODLUST), race)
            end
            "#,
        )
        .unwrap();
}

#[test]
fn a_talent_takes_the_place_of_the_spell_that_it_replaces() {
    env()
        .exec(
            r#"
            Become(2, 3)
            local OLD, NEW = 85256, 383328 -- Templar's Verdict, Final Verdict
            local function Check(shown, other)
                assert(C_SpellBook.FindSpellOverrideByID(OLD) == shown)
                assert(C_Spell.GetOverrideSpell(OLD) == shown)
                assert(C_SpellBook.IsSpellInSpellBook(shown, Player, false))
                assert(not C_SpellBook.IsSpellInSpellBook(other, Player, false))
                local item = C_SpellBook.GetSpellBookItemInfo(C_SpellBook.FindSpellBookSlotForSpell(OLD))
                assert(item.spellID == shown and item.actionID == OLD)
            end
            Check(NEW, OLD)
            assert(C_SpellBook.FindBaseSpellByID(NEW) == OLD and C_Spell.GetBaseSpell(NEW) == OLD)
            assert(C_SpellBook.IsSpellKnown(OLD) and C_SpellBook.IsSpellKnown(NEW))
            assert(C_SpellBook.IsSpellInSpellBook(OLD), 'overrides count unless told otherwise')
            A_Admin.ResetTalents()
            Check(OLD, NEW)
            assert(C_SpellBook.IsSpellKnown(OLD) and not C_SpellBook.IsSpellKnown(NEW))
            "#,
        )
        .unwrap();
}

#[test]
fn times_range_and_charges_come_from_the_client_data() {
    env()
        .exec(
            r#"
            Become(8, 2)
            local fireball = C_Spell.GetSpellInfo(133)
            assert(fireball.name == 'Fireball' and fireball.castTime == 1750, fireball.castTime)
            assert(fireball.minRange == 0 and fireball.maxRange == 40)
            local cooldown, global = GetSpellBaseCooldown(113656) -- Fists of Fury
            assert(cooldown == 24000 and global == 1000)

            Become(10, 1)
            A_Admin.ResetTalents()
            local roll = C_Spell.GetSpellCharges(109132)
            assert(roll.maxCharges == 2 and roll.currentCharges == 2)
            assert(roll.cooldownStartTime == 0 and roll.cooldownDuration == 20)
            assert(C_Spell.GetSpellCharges(113656) == nil, 'not a spell with charges')
            -- Measured in the game by a Brewmaster: Blackout Kick has one charge, Expel Harm none.
            assert(C_Spell.GetSpellCharges(205523).maxCharges == 1)
            assert(C_Spell.GetSpellCharges(322101) == nil)
            A_Admin.SetActionSlot(1, 205523)
            A_Admin.SetActionSlot(2, 109132)
            assert(C_ActionBar.GetActionDisplayCount(1) == '', 'one charge needs no number')
            assert(C_ActionBar.GetActionDisplayCount(2) == '2')
            "#,
        )
        .unwrap();
}

/// Specialization, primary power, and the maximum of every power without talents.
/// PowerType, ChrClassesXPowerTypes, the game table basemp, and what passives of the class and
/// the specialization add: 2 holy power, 1 chi for Windwalker, 15 runic power for Blood.
/// The game itself gave the row of the Brewmaster, 268 (12.2.0.71601-probe7.json).
const POWERS: &str = "\
71 RAGE 1=100;72 RAGE 1=100;73 RAGE 1=100;\
65 MANA 0=250000 9=5;66 MANA 0=250000 9=5;70 MANA 0=250000 9=5;\
253 FOCUS 2=100;254 FOCUS 2=100;255 FOCUS 2=100;\
259 ENERGY 3=100 4=5;260 ENERGY 3=100 4=5;261 ENERGY 3=100 4=5;\
256 MANA 0=250000 13=100;257 MANA 0=250000 13=100;258 INSANITY 0=250000 13=100;\
250 RUNIC_POWER 5=6 6=115;251 RUNIC_POWER 5=6 6=100;252 RUNIC_POWER 5=6 6=100;\
262 MAELSTROM 0=250000 11=100;263 MANA 0=250000 11=100;264 MANA 0=250000 11=100;\
62 MANA 0=250000 16=4;63 MANA 0=250000 16=4;64 MANA 0=250000 16=4;\
265 MANA 0=250000 7=5;266 MANA 0=250000 7=5;267 MANA 0=250000 7=5;\
268 ENERGY 0=250000 3=100 12=4;270 MANA 0=250000 3=100 12=4;269 ENERGY 0=250000 3=100 12=5;\
102 LUNAR_POWER 0=250000 1=100 3=100 4=5 8=100;103 MANA 0=250000 1=100 3=100 4=5 8=100;\
104 MANA 0=250000 1=100 3=100 4=5 8=100;105 MANA 0=250000 1=100 3=100 4=5 8=100;\
577 FURY 17=100 18=100;581 FURY 17=100 18=100;1480 FURY 17=100 18=100;\
1467 MANA 0=250000 19=5;1468 MANA 0=250000 19=5;1473 MANA 0=250000 19=5;";

#[test]
fn every_specialization_has_the_powers_of_its_class() {
    let powers: String = env()
        .eval(
            r#"
            local out = {}
            EachSpec(function(spec)
                A_Admin.ResetTalents()
                local kind, token = UnitPowerType('player')
                assert(UnitPowerMax('player') == UnitPowerMax('player', kind), spec)
                local pools = {}
                for power = 0, 22 do
                    local max = UnitPowerMax('player', power)
                    if max > 0 then pools[#pools + 1] = power .. '=' .. max end
                    assert(UnitHasPowerType('player', power) == (max > 0), spec .. ' ' .. power)
                end
                out[#out + 1] = spec .. ' ' .. token .. ' ' .. table.concat(pools, ' ') .. ';'
            end)
            return table.concat(out)
            "#,
        )
        .unwrap();
    assert_eq!(powers.replace(';', "\n"), POWERS.replace(';', "\n"));
}

#[test]
fn talents_change_the_maximum_of_a_power() {
    env()
        .exec(
            r#"
            Become(12, 1)
            local FURY, UNRESTRAINED_FURY = Enum.PowerType.Fury, 320770 -- 20 more fury
            assert(C_SpellBook.IsSpellKnown(UNRESTRAINED_FURY) and UnitPowerMax('player', FURY) == 120)
            local token
            local frame = CreateFrame('Frame')
            frame:RegisterEvent('UNIT_MAXPOWER')
            frame:SetScript('OnEvent', function(_, _, unit, power) token = unit .. ' ' .. power end)
            A_Admin.ResetTalents()
            assert(UnitPowerMax('player') == 100 and token == 'player FURY', token)
            "#,
        )
        .unwrap();
}

#[test]
fn powers_start_as_the_client_table_says() {
    env()
        .exec(
            r#"
            local function Power(power, unmodified) return UnitPower('player', power, unmodified) end
            Become(6, 1)
            assert(Power(Enum.PowerType.Runes) == 6 and Power(Enum.PowerType.RunicPower) == 0)
            Become(4, 1)
            assert(Power(Enum.PowerType.Energy) == UnitPowerMax('player') and Power(Enum.PowerType.ComboPoints) == 0)
            Become(9, 1)
            local SHARDS = Enum.PowerType.SoulShards
            assert(Power(SHARDS) == 3 and Power(SHARDS, true) == 30 and UnitPowerDisplayMod(SHARDS) == 10)
            assert(UnitPowerMax('player', SHARDS) == 5 and UnitPowerMax('player', SHARDS, true) == 50)
            Become(13, 2)
            assert(Power(Enum.PowerType.Essence) == UnitPowerMax('player', Enum.PowerType.Essence))
            "#,
        )
        .unwrap();
}

#[test]
fn a_supplied_power_survives_a_change_of_talents() {
    env()
        .exec(
            r#"
            Become(4, 1)
            local ENERGY, COMBO = Enum.PowerType.Energy, Enum.PowerType.ComboPoints
            A_Admin.SetPlayerPower(3, 9, COMBO)
            A_Admin.SetPlayerPower(40, UnitPowerMax('player'), ENERGY)
            A_Admin.ResetTalents()
            assert(UnitPower('player', COMBO) == 3 and UnitPowerMax('player', COMBO) == 9)
            assert(UnitPowerMax('player') == 100, 'the maximum of the rules follows the talents')

            -- The other pools stay when a host makes another power the primary one.
            Become(2, 2)
            local mana = UnitPower('player')
            A_Admin.SetPlayerPower(70, 100, Enum.PowerType.Rage)
            assert(UnitPowerType('player') == Enum.PowerType.Rage and UnitPower('player') == 70)
            assert(UnitPower('player', Enum.PowerType.Mana) == mana)
            A_Admin.ResetTalents()
            assert(UnitPowerType('player') == Enum.PowerType.Rage)
            A_Admin.SetPlayerClass(8)
            assert(UnitPowerType('player') == Enum.PowerType.Mana, 'a new class has its own power')
            "#,
        )
        .unwrap();
}

#[test]
fn a_druid_form_shows_its_own_power() {
    env()
        .exec(
            r#"
            local function Form(name)
                for index = 1, GetNumShapeshiftForms() do
                    local _, _, _, spell = GetShapeshiftFormInfo(index)
                    if C_Spell.GetSpellName(spell) == name then CastShapeshiftForm(index) return end
                end
                error('no ' .. name)
            end
            local function Token() return (select(2, UnitPowerType('player'))) end
            for index, own in ipairs({ 'LUNAR_POWER', 'MANA' }) do
                Become(11, index)
                assert(Token() == own, own)
                Form('Bear Form')
                assert(Token() == 'RAGE' and UnitPower('player') == 0)
                Form('Cat Form')
                assert(Token() == 'ENERGY' and UnitPower('player') == UnitPowerMax('player'))
                assert(UnitPowerMax('player', Enum.PowerType.Mana) == 250000)
                Form('Cat Form')
                assert(Token() == own, own .. ' again')
            end
            "#,
        )
        .unwrap();
}

#[test]
fn a_specialization_change_tells_about_the_power() {
    env()
        .exec(
            r#"
            Become(10, 2)
            assert(UnitPowerType('player') == Enum.PowerType.Mana)
            local events = { 'UNIT_DISPLAYPOWER', 'ACTIONBAR_SLOT_CHANGED' }
            local counts = Count(events, function() A_Admin.SetSpec(3) end)
            assert(UnitPowerType('player') == Enum.PowerType.Energy)
            assert(counts.UNIT_DISPLAYPOWER == 1 and counts.ACTIONBAR_SLOT_CHANGED == 1)
            "#,
        )
        .unwrap();
}

#[test]
fn the_example_paladin_keeps_its_action_bar() {
    let bar: String = env()
        .eval(
            r#"
            Become(2, 2)
            local out = {}
            for slot = 1, 180 do
                if HasAction(slot) then out[#out + 1] = slot .. '=' .. Action(slot) end
            end
            return table.concat(out, ' ')
            "#,
        )
        .unwrap();
    assert_eq!(
        bar,
        "1=19750 2=31935 3=275779 4=26573 5=53600 6=85673 7=62124 8=853 9=375576 10=31850 \
         11=86659 12=642"
    );
}

#[test]
fn action_bars_have_the_active_spells_of_the_book() {
    env()
        .exec(
            r#"
            local ASSISTANT, EXAMPLE = 1229376, 66
            local slots = {}
            for _, first in ipairs({ 1, 61, 49, 25, 37 }) do
                for slot = first, first + 11 do slots[#slots + 1] = slot end
            end
            EachSpec(function(spec)
                if spec == EXAMPLE then return end
                local index = 0
                for line = 2, 3 do
                    for _, item in ipairs(Book(line)) do
                        if not item.isPassive and item.spellID ~= ASSISTANT then
                            index = index + 1
                            local slot = slots[index]
                            assert(Action(slot) == item.spellID, spec .. ' slot ' .. slot .. ' ' .. item.name)
                            assert(GetActionTexture(slot), spec .. ' no icon for ' .. item.name)
                        end
                    end
                end
                assert(index > 12, spec .. ' fills the main bar')
                assert(not HasAction(slots[index + 1]), spec .. ' has nothing else')
            end)
            "#,
        )
        .unwrap();
}

#[test]
fn every_specialization_keeps_the_bars_that_the_player_arranged() {
    env()
        .exec(
            r#"
            Become(10, 3)
            local first, second = Action(1), Action(2)
            PickupAction(1)
            PlaceAction(2)
            ClearCursor()
            assert(Action(2) == first and Action(1) ~= first, 'moved')
            local moved = { Action(1), Action(2), Action(3) }
            A_Admin.SetSpec(1)
            assert(Action(1) and Action(2) and Action(2) ~= Action(1))
            assert(C_SpellBook.IsSpellInSpellBook(Action(1)))
            A_Admin.SetSpec(3)
            for slot = 1, 3 do assert(Action(slot) == moved[slot], 'slot ' .. slot) end
            "#,
        )
        .unwrap();
}

#[test]
fn in_the_world_a_talent_change_touches_only_its_own_slots() {
    let env = env();
    env.exec("Become(2, 3)").unwrap();
    wow_ui_sim::startup::fire_startup_events(&env);
    env.exec(
        r#"
        local OLD, NEW = 85256, 383328 -- Templar's Verdict, Final Verdict
        local before, slot_of_new = {}, nil
        for slot = 1, 72 do
            before[slot] = Action(slot)
            if before[slot] == NEW then slot_of_new = slot end
        end
        assert(slot_of_new, 'Final Verdict is on a bar')
        A_Admin.ResetTalents()
        assert(Action(slot_of_new) == OLD, 'the replaced spell is back in its slot')
        for slot = 1, 72 do
            local spell = before[slot]
            if spell and slot ~= slot_of_new and C_SpellBook.IsSpellInSpellBook(spell, Player, false) then
                assert(Action(slot) == spell, 'slot ' .. slot)
            end
            local now = Action(slot)
            assert(not now or C_SpellBook.IsSpellInSpellBook(now), 'unlearned in slot ' .. slot)
        end
        "#,
    )
    .unwrap();
}
