//! The talent trees of every specialization, as the Retail client's tables define them.
//! Independent of any addon. Expected values: TraitTree*, TraitCurrencySource and
//! SpecSetMember of 12.2.0.71601, and talent strings from the live game.
#![cfg(feature = "client-retail")]

use wow_ui_sim::lua_api::WowLuaEnv;

fn env() -> WowLuaEnv {
    let env = WowLuaEnv::new().expect("Failed to create Lua environment");
    // The points below are those of a character at the level cap.
    env.exec("A_Admin.SetPlayerLevel(90)").unwrap();
    env.exec(HELPERS).unwrap();
    env
}

/// `EachSpec(fn)` becomes every specialization in turn; `EachLoadout(spec, fn)` goes through
/// its saved loadouts. `Nodes` and `Points` are about the active loadout if none is given.
const HELPERS: &str = r#"
    function Active()
        local config = C_ClassTalents.GetActiveConfigID()
        return config, C_Traits.GetConfigInfo(config).treeIDs[1]
    end
    function Nodes(saved)
        local config, tree = Active()
        config = saved or config
        local list = {}
        for _, id in ipairs(C_Traits.GetTreeNodes(tree)) do
            list[#list + 1] = C_Traits.GetNodeInfo(config, id)
        end
        return list, config, tree
    end
    function EachSpec(fn)
        local count = 0
        for class = 1, 13 do
            A_Admin.SetPlayerClass(class)
            for index = 1, GetNumSpecializations() do
                A_Admin.SetSpec(index)
                local spec = C_SpecializationInfo.GetSpecializationInfo(index)
                fn(class, spec)
                count = count + 1
            end
        end
        return count
    end
    function EachLoadout(spec, fn)
        local configs = C_ClassTalents.GetConfigIDsBySpecID(spec)
        assert(#configs == 2, spec)
        for _, config in ipairs(configs) do
            fn(config, 'spec ' .. spec .. ' ' .. C_Traits.GetConfigInfo(config).name)
        end
    end
    function Points(saved)
        local config, tree = Active()
        local result = {}
        for i, currency in ipairs(C_Traits.GetTreeCurrencyInfo(saved or config, tree, false)) do
            result[i] = currency
            result[currency.traitCurrencyID] = currency
        end
        return result
    end
    function FirstNode(test)
        for _, node in ipairs(Nodes()) do
            if test(node) then return node end
        end
    end
"#;

#[test]
fn every_class_has_its_own_tree() {
    let trees: String = env()
        .eval(
            r#"
            local trees = {}
            for class = 1, 13 do
                A_Admin.SetPlayerClass(class)
                trees[class] = select(2, Active())
            end
            return table.concat(trees, ',')
            "#,
        )
        .unwrap();
    assert_eq!(
        trees,
        "850,790,774,852,795,750,786,658,720,1000,793,854,872"
    );
}

#[test]
fn every_specialization_spends_all_points_of_level_90() {
    let count: i32 = env()
        .eval(
            r#"
            return EachSpec(function(class, spec)
                local heroes = {}
                EachLoadout(spec, function(config, name)
                    local points = Points(config)
                    assert(points[1].maxQuantity == 34 and points[1].spent == 34, name .. ' class points')
                    assert(points[2].maxQuantity == 34 and points[2].spent == 34, name .. ' spec points')
                    for _, hero in ipairs(C_ClassTalents.GetHeroTalentSpecsForClassSpec(config, spec)) do
                        local info = C_Traits.GetSubTreeInfo(config, hero)
                        local currency = points[info.traitCurrencyID]
                        if info.isActive then
                            assert(currency.maxQuantity == 13 and currency.spent == 13, name .. ' hero points')
                            heroes[#heroes + 1] = hero
                        end
                    end
                    assert(not C_Traits.ConfigHasStagedChanges(config), name .. ' starts applied')
                end)
                assert(#heroes == 2 and heroes[1] ~= heroes[2], 'spec ' .. spec .. ' shows both hero trees')
                assert(tContains(heroes, C_ClassTalents.GetActiveHeroTalentSpec()), 'spec ' .. spec)
                assert(not C_ClassTalents.HasUnspentTalentPoints(), 'spec ' .. spec)
                assert(not C_ClassTalents.HasUnspentHeroTalentPoints(), 'spec ' .. spec)
            end)
            "#,
        )
        .unwrap();
    assert_eq!(count, 40);
}

#[test]
fn the_build_of_every_specialization_is_valid() {
    env()
        .exec(
            r#"
            EachSpec(function(class, spec)
                EachLoadout(spec, function(config, loadout)
                    for _, node in ipairs(Nodes(config)) do
                        if node.ranksPurchased > 0 then
                            local name = ('%s node %d'):format(loadout, node.ID)
                            assert(node.isVisible and node.isAvailable, name)
                            assert(node.meetsEdgeRequirements and not node.isDisplayError, name)
                            assert(node.currentRank <= node.maxRanks, name)
                            assert(node.activeEntry, name .. ' has no entry')
                        end
                    end
                end)
            end)
            "#,
        )
        .unwrap();
}

/// Three talents of Mountain Thane build on Thunder Clap of the class tree.
#[test]
fn a_talent_without_the_one_it_requires_is_an_error() {
    let errors: String = env()
        .eval(
            r#"
            local THUNDER_CLAP, MOUNTAIN_THANE = 90343, 61
            A_Admin.SetPlayerClass(1)
            A_Admin.SetSpec(2)
            local config = Active()
            assert(C_ClassTalents.GetActiveHeroTalentSpec() == MOUNTAIN_THANE)
            assert(C_Traits.RefundRank(config, THUNDER_CLAP))
            local errors = {}
            for _, node in ipairs(Nodes()) do
                if node.isDisplayError and node.ranksPurchased > 0 then
                    errors[#errors + 1] = node.ID
                    for _, id in ipairs(node.conditionIDs) do
                        local cond = C_Traits.GetConditionInfo(config, id)
                        if not cond.isMet then errors[#errors + 1] = cond.tooltipFormat end
                    end
                end
            end
            assert(C_Traits.PurchaseRank(config, THUNDER_CLAP))
            assert(not FirstNode(function(n) return n.isDisplayError and n.ranksPurchased > 0 end))
            return table.concat(errors, ',')
            "#,
        )
        .unwrap();
    assert_eq!(
        errors,
        "94785,Requires Thunder Clap talent,94797,Requires Thunder Clap talent,\
         94816,Requires Thunder Clap talent"
    );
}

#[test]
fn every_specialization_sees_two_hero_trees_of_its_own() {
    env()
        .exec(
            r#"
            EachSpec(function(class, spec)
                local nodes, config = Nodes()
                local trees, level = C_ClassTalents.GetHeroTalentSpecsForClassSpec(nil, spec)
                assert(#trees == 2 and level == 71, 'spec ' .. spec)
                local count, choices = {}, 0
                for _, node in ipairs(nodes) do
                    if node.isVisible then
                        if node.type == Enum.TraitNodeType.SubTreeSelection then
                            choices = choices + 1
                            assert(#node.entryIDs == 2)
                        elseif node.subTreeID then
                            count[node.subTreeID] = (count[node.subTreeID] or 0) + 1
                        end
                    end
                end
                assert(choices == 1, 'spec ' .. spec .. ' sees ' .. choices .. ' hero choices')
                local active = 0
                for _, id in ipairs(trees) do
                    assert(count[id] == 14, ('spec %d tree %d'):format(spec, id))
                    if C_Traits.GetSubTreeInfo(config, id).isActive then active = active + 1 end
                end
                assert(active == 1, 'spec ' .. spec)
            end)
            "#,
        )
        .unwrap();
}

#[test]
fn every_visible_talent_has_a_name_and_an_icon() {
    let missing: String = env()
        .eval(
            r#"
            local missing = {}
            EachSpec(function(class, spec)
                local nodes, config = Nodes()
                for _, node in ipairs(nodes) do
                    for _, id in ipairs(node.isVisible and node.maxRanks > 0 and node.entryIDs or {}) do
                        local entry = C_Traits.GetEntryInfo(config, id)
                        if entry.definitionID then
                            local info = C_Traits.GetDefinitionInfo(entry.definitionID)
                            local spell = info.spellID and C_Spell.GetSpellInfo(info.spellID)
                            local named = (info.overrideName or '') ~= '' or spell and spell.name ~= ''
                            local icon = info.overrideIcon or spell and spell.iconID
                            if not named or not icon or icon == 0 then
                                missing[#missing + 1] = spec .. ':' .. node.ID
                            end
                        end
                    end
                end
            end)
            return table.concat(missing, ' ')
            "#,
        )
        .unwrap();
    // Two Mistweaver talents have neither a spell nor a name in the client's own tables.
    assert_eq!(missing, "270:101093 270:101103");
}

#[test]
fn edges_lead_down_to_visible_nodes() {
    env()
        .exec(
            r#"
            EachSpec(function(class, spec)
                local byID, edges = {}, 0
                for _, node in ipairs(Nodes()) do byID[node.ID] = node end
                for _, node in pairs(byID) do
                    for _, edge in ipairs(node.isVisible and node.visibleEdges or {}) do
                        local target = byID[edge.targetNode]
                        assert(target and target.isVisible, ('spec %d node %d'):format(spec, node.ID))
                        assert(target.posY > node.posY, ('spec %d node %d points up'):format(spec, node.ID))
                        edges = edges + 1
                    end
                end
                assert(edges > 100, ('spec %d has %d edges'):format(spec, edges))
            end)
            "#,
        )
        .unwrap();
}

#[test]
fn gates_open_with_points_spent_above_them() {
    env()
        .exec(
            r#"
            EachSpec(function(class, spec)
                local config, tree = Active()
                local gates = C_Traits.GetTreeInfo(config, tree).gates
                assert(#gates == 4, ('spec %d has %d gates'):format(spec, #gates))
                for _, gate in ipairs(gates) do
                    local cond = C_Traits.GetConditionInfo(config, gate.conditionID)
                    assert(cond.isGate and cond.isMet and cond.spentAmountRequired == 0, spec)
                end
                assert(C_Traits.ResetTree(config, tree))
                local required = {}
                for _, gate in ipairs(C_Traits.GetTreeInfo(config, tree).gates) do
                    local cond = C_Traits.GetConditionInfo(config, gate.conditionID)
                    assert(not cond.isMet, spec)
                    local node = C_Traits.GetNodeInfo(config, gate.topLeftNodeID)
                    assert(node.isVisible and not node.isAvailable and not node.canPurchaseRank, spec)
                    required[#required + 1] = cond.spentAmountRequired
                end
                table.sort(required)
                -- Mage's class tree opens at 20 points, most others at 23.
                local points = table.concat(required, ',')
                assert(points == '8,8,20,20' or points == '8,8,20,23', spec .. ': ' .. points)
                assert(C_Traits.RollbackConfig(config))
                assert(not C_Traits.ConfigHasStagedChanges(config))
            end)
            "#,
        )
        .unwrap();
}

#[test]
fn purchase_and_refund_follow_points_and_edges() {
    env()
        .exec(
            r#"
            A_Admin.SetPlayerClass(8)
            local config, tree = Active()
            local spent = FirstNode(function(n) return n.isVisible and n.ranksPurchased == 0
                and not n.subTreeID and n.isAvailable and n.meetsEdgeRequirements end)
            assert(not spent.canPurchaseRank and not C_Traits.PurchaseRank(config, spent.ID), 'no points left')

            assert(C_Traits.ResetTree(config, tree))
            local any, class, spec = C_ClassTalents.HasUnspentTalentPoints()
            assert(any and class == 34 and spec == 34, ('%d %d'):format(class, spec))
            local top = FirstNode(function(n) return n.canPurchaseRank and n.type == 0
                and n.maxRanks == 1 and #n.visibleEdges > 0 end)
            local below = top.visibleEdges[1].targetNode
            assert(not C_Traits.GetNodeInfo(config, below).meetsEdgeRequirements)
            assert(not C_Traits.PurchaseRank(config, below), 'not connected yet')
            assert(C_Traits.PurchaseRank(config, top.ID))
            assert(not C_Traits.PurchaseRank(config, top.ID), 'already full')
            assert(C_Traits.GetNodeInfo(config, below).meetsEdgeRequirements)
            assert(C_Traits.GetNodeInfo(config, top.ID).visibleEdges[1].isActive)
            assert(C_Traits.ConfigHasStagedChanges(config))
            assert(C_Traits.RefundRank(config, top.ID))
            assert(not C_Traits.RefundRank(config, top.ID), 'nothing to refund')
            assert(select(2, C_ClassTalents.HasUnspentTalentPoints()) == 34)
            "#,
        )
        .unwrap();
}

#[test]
fn refund_removes_the_talents_below_only_when_asked() {
    env()
        .exec(
            r#"
            local config = Active()
            local function Broken()
                return FirstNode(function(n) return n.ranksPurchased > 0 and not n.meetsEdgeRequirements end)
            end
            local root
            for _, node in ipairs(Nodes()) do
                if not root and node.ranksPurchased > 0 and node.type == 0 and not node.subTreeID then
                    assert(C_Traits.RefundRank(config, node.ID))
                    if Broken() then root = node.ID end
                    if not root then C_Traits.RollbackConfig(config) end
                end
            end
            assert(root and Broken(), 'a refunded parent leaves its children behind')
            assert(C_Traits.RollbackConfig(config) and not Broken())
            assert(C_Traits.RefundRank(config, root, true))
            assert(not Broken(), 'clearEdges refunds them too')
            "#,
        )
        .unwrap();
}

#[test]
fn hero_talents_follow_the_chosen_tree() {
    env()
        .exec(
            r#"
            A_Admin.SetPlayerClass(11)
            local config = Active()
            local choice = FirstNode(function(n) return n.isVisible and n.type == 3 end)
            local before = C_ClassTalents.GetActiveHeroTalentSpec()
            local other
            for _, id in ipairs(choice.entryIDs) do
                if id ~= choice.activeEntry.entryID then other = id end
            end
            assert(C_Traits.SetSelection(config, choice.ID, other))
            local after = C_ClassTalents.GetActiveHeroTalentSpec()
            assert(after ~= before and after == C_Traits.GetEntryInfo(config, other).subTreeID)
            assert(C_Traits.GetSubTreeInfo(config, after).isActive)
            assert(not C_Traits.GetSubTreeInfo(config, before).isActive)
            local unspent, points = C_ClassTalents.HasUnspentHeroTalentPoints()
            assert(unspent and points == 13, points)
            "#,
        )
        .unwrap();
}

#[test]
fn points_follow_the_level() {
    let points: String = env()
        .eval(
            r#"
            local result = {}
            for _, level in ipairs({9, 10, 70, 71, 80, 90}) do
                A_Admin.SetPlayerLevel(level)
                local points = Points()
                local hero = C_ClassTalents.GetActiveHeroTalentSpec()
                local id = hero and C_Traits.GetSubTreeInfo(Active(), hero).traitCurrencyID
                result[#result + 1] = ('%d:%d/%d/%d'):format(level, points[1].maxQuantity or 0,
                    points[2].maxQuantity or 0, id and points[id].maxQuantity or 0)
            end
            return table.concat(result, ' ')
            "#,
        )
        .unwrap();
    assert_eq!(
        points,
        "9:0/0/0 10:1/0/0 70:31/30/0 71:31/30/1 80:31/30/10 90:34/34/13"
    );
}

#[test]
fn loadout_strings_survive_a_round_trip_for_every_specialization() {
    env()
        .exec(
            r#"
            EachSpec(function(class, spec)
                local config = Active()
                local text = C_Traits.GenerateImportString(config)
                A_Admin.ResetTalents()
                assert(C_Traits.GenerateImportString(config) ~= text, spec)
                assert(A_Admin.ImportTalentLoadout(text))
                assert(C_Traits.GenerateImportString(config) == text, spec)
                assert(not C_Traits.ConfigHasStagedChanges(config), spec)
            end)
            "#,
        )
        .unwrap();
}

/// Strings of patch 12.1.7 that a talent guide publishes (method.gg, Brewmaster, 10 December
/// 2026): one with an empty hash, one with the hash that the game writes.
const LIVE_STRINGS: [&str; 2] = [
    "CwQAAAAAAAAAAAAAAAAAAAAAAAAAAwMbbGzwYWmxGzMjBAAAAAAYZBzEzMwMMzGDmZmZY2GmxMLPALbPwy2sNmBAAshAAAMbzSzMzsxwGAzMMNGAAwA",
    "CwQAQnG51S19isUJoJoTeJ/IKDAAAgZbzYGGzyMzGzMjBAAAAAAYZBzEzMwMM2MMmZmZY2YmxYZYZ7BW2mNMLAAwGCAAwsNLNzMzGDbAMzw0YAAAD",
];

#[test]
fn a_string_from_the_live_game_becomes_the_character() {
    let env = env();
    for text in LIVE_STRINGS {
        env.exec(&format!(
            r#"
            assert(A_Admin.ImportTalentLoadout('{text}'))
            assert(select(2, UnitClass('player')) == 'MONK')
            assert(PlayerUtil == nil or C_SpecializationInfo.GetSpecialization() == 1)
            local points = Points()
            assert(points[1].spent == 34 and points[2].spent == 34)
            assert(select(2, C_ClassTalents.HasUnspentHeroTalentPoints()) == 0)
            "#
        ))
        .unwrap();
    }
    // The hash is not known here, so an export carries an empty one; the rest is the same.
    let export: String = env
        .eval(&format!(
            "A_Admin.ImportTalentLoadout('{}'); return C_Traits.GenerateImportString(Active())",
            LIVE_STRINGS[0]
        ))
        .unwrap();
    assert_eq!(
        export.trim_end_matches('A'),
        LIVE_STRINGS[0].trim_end_matches('A')
    );
}

#[test]
fn a_wrong_string_is_refused_and_changes_nothing() {
    env()
        .exec(
            r#"
            local config = Active()
            local before = C_Traits.GenerateImportString(config)
            for _, text in ipairs({'', 'not a string!', 'CwQA', before:sub(1, -9), 'D' .. before:sub(2)}) do
                local ok, reason = A_Admin.ImportTalentLoadout(text)
                assert(ok == false and #reason > 0, text)
            end
            assert(C_Traits.GenerateImportString(config) == before)
            "#,
        )
        .unwrap();
}

#[test]
fn starter_build_leads_to_a_full_tree() {
    env()
        .exec(
            r#"
            A_Admin.SetPlayerClass(13)
            local config = Active()
            A_Admin.ResetTalents()
            assert(C_ClassTalents.GetHasStarterBuild())
            C_ClassTalents.SetStarterBuildActive(true)
            for _ = 1, 100 do
                local node, entry = C_ClassTalents.GetNextStarterBuildPurchase()
                if not node then break end
                local bought = C_Traits.PurchaseRank(config, node) or C_Traits.SetSelection(config, node, entry)
                assert(bought, node)
            end
            assert(not C_ClassTalents.HasUnspentTalentPoints())
            "#,
        )
        .unwrap();
}

#[test]
fn other_configs_keep_their_own_talents() {
    env()
        .exec(
            r#"
            local config = Active()
            local ids = C_ClassTalents.GetConfigIDsBySpecID(C_SpecializationInfo.GetSpecializationInfo(
                C_SpecializationInfo.GetSpecialization()))
            local other = ids[1] == config and ids[2] or ids[1]
            local text = C_Traits.GenerateImportString(other)
            A_Admin.ResetTalents()
            assert(C_Traits.GenerateImportString(other) == text)
            assert(#C_ClassTalents.GetConfigIDsBySpecID(268) == 0, 'loadouts of another class')
            assert(C_Traits.GetConfigInfo(other).type == Enum.TraitConfigType.Combat)
            "#,
        )
        .unwrap();
}

#[test]
fn a_string_can_be_viewed_without_changing_the_character() {
    env()
        .exec(
            r#"
            local before = C_Traits.GenerateImportString(Active())
            local view = Constants.TraitConsts.VIEW_TRAIT_CONFIG_ID
            C_ClassTalents.InitializeViewLoadout(268, 90)
            assert(C_Traits.GetConfigInfo(view).treeIDs[1] == 1000)
            local node
            for _, id in ipairs(C_Traits.GetTreeNodes(1000)) do
                local info = C_Traits.GetNodeInfo(view, id)
                if info.canPurchaseRank and info.type == 0 then node = info break end
            end
            assert(C_ClassTalents.ViewLoadout({{nodeID = node.ID, ranksGranted = 0,
                ranksPurchased = 1, selectionEntryID = node.entryIDs[1]}}, ''))
            assert(C_Traits.GetNodeInfo(view, node.ID).ranksPurchased == 1)
            assert(C_Traits.GenerateImportString(Active()) == before)
            assert(C_ClassTalents.GetActiveConfigID() ~= view)
            "#,
        )
        .unwrap();
}
