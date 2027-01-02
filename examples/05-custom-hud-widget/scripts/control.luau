--!strict
-- Adds a custom menu page, safe-zone HUD counter, toast, and persistent mod.storage count.

local show_hud: boolean = true

local function battle_count(): number
    local raw: StorageEntry? = mod.storage.battles
    if type(raw) == "number" then
        return raw
    end
    return 0
end

local function reset_battles(): ()
    mod.storage.battles = 0
    mod.save_storage()
    ui.toast("Battle counter reset.", "info")
end

ui.menu.page({ key = "hud_page", label = "Battle Counter" })
ui.menu.toggle({
    key = "show_hud",
    label = "Show counter HUD",
    parent = "hud_page",
    default = true,
}, function(value: SettingValue, _key: string): ()
    show_hud = value == true
end)
ui.menu.button({
    key = "reset_count",
    label = "Reset saved count",
    parent = "hud_page",
}, reset_battles)

mods.on("battle.start", function(): boolean?
    local next_count: number = battle_count() + 1
    mod.storage.battles = next_count
    mod.save_storage()
    ui.toast("Battle #" .. tostring(next_count), "info")
    return nil
end)

ui.hud(function(_frame: number): ()
    if not show_hud then
        return
    end
    local vp: ViewportInfo = ui.viewport()
    local x: number = vp.safe_x + 16
    local y: number = vp.safe_y + 16
    ui.panel(x, y, 168, 32, 0x1B263B)
    ui.text(x + 10, y + 8, "Battles: " .. tostring(battle_count()), 0xF4F6FA, 16)
end)

return {}
