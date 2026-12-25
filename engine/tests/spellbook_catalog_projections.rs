#![cfg(any(feature = "client-retail", feature = "client-wowforever"))]

use wow_ui_sim::lua_api::WowLuaEnv;

#[test]
fn spellbook_identity_and_classification_follow_catalog_rows() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(
        r#"
        local book = C_SpellBook
        local bank = Enum.SpellBookSpellBank.Player
        assert(book.IsAutoAttackSpellBookItem(1, bank))
        assert(not book.IsAutoAttackSpellBookItem(2, bank))
        local passives, offSpecs = 0, 0
        for index = 1, book.GetNumSpellBookSkillLines() do
            local line = book.GetSpellBookSkillLineInfo(index)
            for slot = line.itemIndexOffset + 1, line.itemIndexOffset + line.numSpellBookItems do
                local item = book.GetSpellBookItemInfo(slot, bank)
                assert(book.GetSpellBookItemSkillLineIndex(slot, bank) == index)
                assert(book.IsSpellBookItemPassive(slot, bank) == item.isPassive)
                assert(book.IsSpellBookItemOffSpec(slot, bank) == item.isOffSpec)
                passives = passives + (item.isPassive and 1 or 0)
                offSpecs = offSpecs + (item.isOffSpec and 1 or 0)
            end
        end
        assert(passives > 0 and offSpecs > 0)
        assert(book.GetSpellBookItemSkillLineIndex(1, Enum.SpellBookSpellBank.Pet) == nil)
        assert(not book.IsAutoAttackSpellBookItem(1, Enum.SpellBookSpellBank.Pet))
    "#,
    )
    .unwrap();
}

#[test]
fn spellbook_text_and_targets_follow_actual_spells() {
    let env = WowLuaEnv::new().unwrap();
    env.exec(r#"
        local book, bank = C_SpellBook, Enum.SpellBookSpellBank.Player
        assert(book.GetSpellBookItemLink(1, bank):find('spell:6603', 1, true))
        assert(book.GetSpellBookItemLink(2, bank):find('spell:8690', 1, true))
        assert(book.GetSpellBookItemDescription(1, bank) == C_Spell.GetSpellDescription(6603))
        assert(book.GetSpellBookItemDescription(2, bank) == C_Spell.GetSpellDescription(8690))
        assert(book.IsSpellBookItemHelpful(2, bank))
        assert(not book.IsSpellBookItemHelpful(1, bank))
        assert(not book.IsSpellBookItemHarmful(2, bank))
        assert(book.IsSpellBookItemHarmful(book.FindSpellBookSlotForSpell(853), bank))
        local smithSlot = book.FindSpellBookSlotForSpell(2018)
        assert(book.GetSpellBookItemTradeSkillLink(smithSlot, bank) == nil)
        local blacksmith = '|cffffd000|Htrade:Player-1:2018:1:1|h[Blacksmithing]|h|r'
        local smelt = '|cffffd000|Htrade:Player-1:2657:1:1|h[Smelt Copper]|h|r'
        A_Admin.SetSpellTradeSkillLink(2018, blacksmith)
        A_Admin.SetSpellTradeSkillLink(2657, smelt)
        assert(book.GetSpellBookItemTradeSkillLink(smithSlot, bank) == blacksmith)
        local smeltSlot = book.FindSpellBookSlotForSpell(2657)
        assert(book.GetSpellBookItemTradeSkillLink(smeltSlot, bank) == smelt)
        A_Admin.SetSpellTradeSkillLink(2018, nil)
        assert(book.GetSpellBookItemTradeSkillLink(smithSlot, bank) == nil)
        assert(book.GetSpellBookItemTradeSkillLink(smeltSlot, bank) == smelt)
    "#).unwrap();
}

#[test]
fn original_spellbook_filters_passive_rows() {
    let env = crate::common::panel_fixtures::setup_env();
    crate::common::supply_empty_forever_spellbook_outfits(&env);
    env.exec(ORIGINAL_SPELLBOOK_FILTERS_PASSIVE_ROWS_LUA)
    .unwrap();
}

const ORIGINAL_SPELLBOOK_FILTERS_PASSIVE_ROWS_LUA: &str = r#"
        SetCVar('spellBookHidePassives', '0')
        PlayerSpellsUtil.ToggleSpellBookFrame()
        assert(PlayerSpellsFrame.SpellBookFrame:IsShown())
        assert(C_AddOns.IsAddOnLoaded('Blizzard_PlayerSpells'))
        local book = PlayerSpellsFrame.SpellBookFrame
        local filter = book:GetSpellBookItemFilterInstance()
        assert(filter(4, Enum.SpellBookSpellBank.Player))
        assert(filter(27, Enum.SpellBookSpellBank.Player))
        SetCVar('spellBookHidePassives', '1')
        filter = book:GetSpellBookItemFilterInstance()
        assert(filter(4, Enum.SpellBookSpellBank.Player))
        assert(not filter(27, Enum.SpellBookSpellBank.Player))
        local edit = ChatFrame1EditBox
        ChatFrameUtil.ActivateChat(edit)
        A_Admin.SetShiftKeyDown(true)
        assert(IsModifiedClick('CHATLINK'))
        local count = 0
        for _, item in book.PagedSpellsFrame:EnumerateFrames() do
            if item:IsVisible() and item.HasValidData and item:HasValidData()
                and item.Button and not item.isOffSpec then
                local id = item.spellBookItemInfo.spellID
                if id and C_Spell.GetSpellName(id) then
                    edit:SetText('')
                    item.Button:Click('LeftButton')
                    assert(edit:GetText():find('spell:'..id, 1, true), edit:GetText())
                    count = count + 1
                    if count == 2 then break end
                end
            end
        end
        A_Admin.SetShiftKeyDown(false)
        assert(count == 2)
    "#;

#[test]
fn spellbook_supplemental_queries_follow_spell_and_player_facts() {
    let env = crate::common::panel_fixtures::setup_env();
    crate::common::supply_empty_forever_spellbook_outfits(&env);
    // A chosen talent can have the place of Crusader Strike.
    #[cfg(feature = "client-retail")]
    env.exec("A_Admin.ResetTalents()").unwrap();
    let player_guid: String = env.eval("return UnitGUID('player')").unwrap();
    supply_spellbook_facts(&env, player_guid);
    env.exec(SUPPLEMENTAL_SPELLBOOK_LUA).unwrap();
    env.state().borrow_mut().player.power = 0;
    env.exec("local usable, low = C_SpellBook.IsSpellBookItemUsable(C_SpellBook.FindSpellBookSlotForSpell(853), Enum.SpellBookSpellBank.Player); assert(not usable and low)").unwrap();
}

fn supply_spellbook_facts(env: &WowLuaEnv, player_guid: String) {
    use wow_ui_sim::c_api::c_action_bar_queries::ActionSpellRange;
    use wow_ui_sim::c_api::c_spec::PvpTalentInfoRecord;
    let mut sim = env.state().borrow_mut();
    sim.pvp_talents.info_by_id.insert(1, PvpTalentInfoRecord {spell_id:853, ..Default::default()});
    sim.action_spell_ranges.insert(853, ActionSpellRange {has_range_requirements:true, in_range_by_guid: [(player_guid.clone(),true)].into()});
    sim.action_spell_ranges.insert(275779, ActionSpellRange {has_range_requirements:true, in_range_by_guid: [(player_guid,false)].into()});
    sim.ranged_auto_attack_spell_id = 35395; // supplied scenario identifier, not a native classification
    sim.player.power = 10_000;
    sim.player.power_max = 10_000;
    sim.player.power_type = 0;
}

const SUPPLEMENTAL_SPELLBOOK_LUA: &str = r#"
    local b, bank = C_SpellBook, Enum.SpellBookSpellBank.Player
    local function slot(spell) return (assert(b.FindSpellBookSlotForSpell(spell))) end
    local hearthstone, strike, light = slot(8690), slot(35395), slot(19750)
    local hammer, judgment, passive = slot(853), slot(275779), 1
    while not b.IsSpellBookItemPassive(passive, bank) do passive = passive + 1 end
    assert(not b.ContainsAnyDisenchantSpell())
    A_Admin.LearnSpell(13262)
    assert(b.ContainsAnyDisenchantSpell())
    A_Admin.UnlearnSpell(13262)
    assert(not b.ContainsAnyDisenchantSpell())
    local free = {} -- levels at which the class learns nothing else
    for level = 2, 70 do
        if #b.GetCurrentLevelSpells(level) == 0 then free[#free + 1] = level end
    end
    A_Admin.SetSpellLearnLevel(35395, free[1])
    A_Admin.SetSpellLearnLevel(853, free[2])
    assert(b.GetCurrentLevelSpells(free[1])[1] == 35395 and #b.GetCurrentLevelSpells(free[1]) == 1)
    assert(b.GetCurrentLevelSpells(free[2])[1] == 853 and #b.GetCurrentLevelSpells(free[2]) == 1)
    local first, second = GetProfessions()
    assert(b.GetSkillLineIndexByID(164) == first and b.GetSkillLineIndexByID(186) == second)
    assert(b.GetSkillLineIndexByID(999999) == nil)
    A_Admin.SetSpellBookClassTalent(35395, true)
    assert(b.IsClassTalentSpellBookItem(strike, bank) and not b.IsClassTalentSpellBookItem(light, bank))
    assert(b.IsPvPTalentSpellBookItem(hammer, bank) and not b.IsPvPTalentSpellBookItem(strike, bank))
    assert(b.IsRangedAutoAttackSpellBookItem(strike, bank) and not b.IsRangedAutoAttackSpellBookItem(1, bank))
    assert(b.SpellBookItemHasRange(hammer, bank) and not b.SpellBookItemHasRange(hearthstone, bank))
    assert(b.IsSpellBookItemInRange(hammer, bank, 'player') == true)
    assert(b.IsSpellBookItemInRange(judgment, bank, 'player') == false)
    assert(b.IsSpellBookItemInRange(judgment, bank, 'missing') == nil)
    local usable, low = b.IsSpellBookItemUsable(hammer, bank)
    assert(usable and not low)
    assert(not b.IsSpellBookItemUsable(passive, bank))
"#;
