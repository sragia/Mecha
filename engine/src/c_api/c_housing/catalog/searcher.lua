-- Catalog lifecycle retained from the temporary owner; data comes only from Rust.
local publish_items = ...

-- The switches of a search and how they start. Each has a Set, an Is...Active and a Toggle method.
local SWITCHES = {
  AllowedIndoors = true,
  AllowedOutdoors = true,
  Collected = true,
  Uncollected = true,
  BaseVariantOnly = false,
  BuyFromUIOnly = false,
  CustomizableOnly = false,
  FirstAcquisitionBonusOnly = false,
  StoredOnly = false,
}

return function()
  local all_category_id = Constants.HousingCatalogConsts.HOUSING_CATALOG_ALL_CATEGORY_ID
  local state = {
    searchText = nil,
    filteredCategoryID = all_category_id,
    filteredSubcategoryID = nil,
    sortType = Enum.HousingCatalogSortType and Enum.HousingCatalogSortType.Alphabetical or 0,
    editorModeContext = nil,
    autoUpdate = false,
    searchItems = {},
    searchResults = {},
    callback = nil,
    inProgress = false,
    tagGroups = {},
  }

  local function refresh()
    -- Filters are retained parameters, not modeled matching predicates.
    state.searchItems = publish_items()
    state.searchResults = publish_items()
    state.inProgress = false
    if state.callback then
      state.callback()
    end
  end

  -- With automatic updates, one search follows in the next frame, however many parameters change until then.
  local function changed()
    if not state.autoUpdate or state.inProgress then return end
    state.inProgress = true
    C_Timer.After(0, function()
      if state.inProgress then refresh() end
    end)
  end

  local searcher = {}
  for name, start in pairs(SWITCHES) do
    local active = start
    local function set(enabled)
      active = not not enabled
      changed()
    end
    searcher["Set" .. name] = function(_, enabled) set(enabled) end
    searcher["Toggle" .. name] = function() set(not active) end
    searcher["Is" .. name .. "Active"] = function() return active end
  end

  function searcher:SetResultsUpdatedCallback(callback) state.callback = callback end
  function searcher:SetAutoUpdateOnParamChanges(enabled) state.autoUpdate = not not enabled end
  function searcher:SetEditorModeContext(mode) state.editorModeContext = mode; changed() end
  function searcher:GetEditorModeContext() return state.editorModeContext end
  function searcher:SetSortType(sortType) state.sortType = sortType; changed() end
  function searcher:GetSortType() return state.sortType end
  function searcher:SetFilteredCategoryID(categoryID)
    state.filteredCategoryID = categoryID or all_category_id
    changed()
  end
  function searcher:GetFilteredCategoryID() return state.filteredCategoryID end
  function searcher:SetFilteredSubcategoryID(subcategoryID) state.filteredSubcategoryID = subcategoryID; changed() end
  function searcher:GetFilteredSubcategoryID() return state.filteredSubcategoryID end
  function searcher:SetSearchText(searchText) state.searchText = searchText; changed() end
  function searcher:GetSearchText() return state.searchText end

  function searcher:SetAllInFilterTagGroup(groupID, enabled)
    state.tagGroups[groupID] = { all = not not enabled }
    changed()
  end
  function searcher:SetFilterTagStatus(groupID, tagID, enabled)
    local group = state.tagGroups[groupID] or { all = false }
    state.tagGroups[groupID] = group
    group[tagID] = not not enabled
    changed()
  end
  function searcher:GetFilterTagStatus(groupID, tagID)
    local group = state.tagGroups[groupID]
    if not group then return false end
    if group[tagID] == nil then return group.all end
    return group[tagID]
  end
  function searcher:ToggleFilterTag(groupID, tagID)
    self:SetFilterTagStatus(groupID, tagID, not self:GetFilterTagStatus(groupID, tagID))
  end

  function searcher:IsSearchInProgress() return state.inProgress end
  function searcher:GetSearchCount() return #state.searchResults end
  function searcher:GetNumSearchItems() return #state.searchResults end
  function searcher:GetAllSearchItems() return state.searchItems end
  function searcher:GetCatalogSearchResults() return state.searchResults end
  function searcher:RunSearch() refresh() end

  refresh()
  return searcher
end
