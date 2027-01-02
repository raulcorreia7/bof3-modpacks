--!strict
-- Demonstrates lighting.pulse, particles.emit, haptics.play, and conditional mod settings.

local settings: Settings = mod.settings

local function to_number(value: SettingValue, fallback: number): number
    if type(value) == "number" then
        return value
    end
    return fallback
end

settings.on_change("light_gain", function(value: SettingValue, _key: string): ()
    ui.toast("Spell light strength: " .. tostring(value) .. "%", "info")
end)

events.on("battle.spell_cast", function(_event: StructuredEventData): ()
    if settings.get("fx_enabled") ~= true then
        return
    end
    local gain: number = to_number(settings.get("light_gain"), 100) / 100
    lighting.pulse({
        color_rgb = 0xFF8833,
        radius = 96,
        intensity = math.min(0.18, 0.14 * gain),
        duration_sec = 0.35,
    })
    particles.emit({
        kind = "ember",
        count = 16,
        color_rgb = 0xFF9944,
        speed = 70,
        life_sec = 0.6,
    })
    if settings.get("rumble_enabled") == true then
        haptics.play({
            keyframes = {
                { low = 0.5, high = 0.3, shake_amp = 0.2, duration_ms = 90 },
            },
        })
    end
end)

return {}
