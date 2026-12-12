--!strict
-- Generate a native Enhanced config. No script runs inside the game.
local profile = ...
local light = profile == "light"
local qol = profile == "comfort"
local aurora = profile == "aurora"
assert(profile == "hd" or light or qol or aurora, "Choose hd, light, comfort or aurora")

local function setting(name: string, value: string | number | boolean)
    local text = if type(value) == "string" then string.format("%q", value) else tostring(value)
    print(name .. " = " .. text)
end

print("[video]")
setting("internal_res", if light then 2 else 4)
setting("aspect", "display")
setting("widescreen", if light then "off" else "16_9")
setting("present_shader", if light then "sharp_bilinear" else "pixel_art_aa")
setting("tex_3d_filter", "sharp_bilinear")
setting("texture_policy", "polys_only")
setting("texture_scale", "2x")
setting("texture_scale_algo", if light then "mmpx" else "xbrz")
setting("post_aa", if light then "off" else "smaa")
setting("color_24bit", true)
setting("chroma_smooth", true)
setting("dither", if light then "auto" else "deband")
setting("display_effect", if light then "off" else "ember")
setting("vsync", "auto")

if qol then
    setting("flash_reduction", true)
    print("[audio]")
    setting("pause_on_focus_loss", true)
    setting("mute_on_focus_loss", true)
    print("[gameplay]")
    setting("rewind_enabled", true)
    setting("fast_forward_speed", 3)
    setting("mute_fast_forward", true)
    print("[radial]")
    setting("slot_1", "fast_forward")
    setting("slot_4", "save")
end

if aurora then
    print("[ember]")
    print("colors = [0xC073FF, 0xFFE593]")
end
