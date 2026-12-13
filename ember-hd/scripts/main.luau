--!strict
-- Generate a native Enhanced config. No script runs inside the game.
local args: {string} = {...}
local profile = args[1]
local light = profile == "light"
local qol = profile == "comfort"
local aurora = profile == "aurora"
local prism = profile == "prism"
assert(profile == "hd" or light or qol or aurora or prism, "Choose hd, light, comfort, aurora or prism")

-- Validate the entire palette before printing any TOML.
local colors = {"0xC073FF", "0xFFE593"}
if #args > 1 then
    assert(aurora, "Only aurora accepts color arguments")
    assert(#args <= 5, "Choose at most four colors")
    colors = {}
    for i = 2, #args do
        local rgb = args[i]
        assert(#rgb == 6 and string.match(rgb, "^%x+$"), "Use six hex digits per color, e.g. C073FF")
        table.insert(colors, "0x" .. string.upper(rgb))
    end
end

local function setting(name: string, value: string | number | boolean)
    local text = if type(value) == "string" then string.format("%q", value) else tostring(value)
    print(name .. " = " .. text)
end

print("[video]")
setting("internal_res", if light then 2 else 4)
setting("aspect", "display")
setting("widescreen", if light then "off" else "auto")
setting("present_shader", if light then "sharp_bilinear" elseif prism then "cas" else "pixel_art_aa")
setting("tex_3d_filter", "sharp_bilinear")
setting("texture_policy", if light or prism then "polys_only" else "all")
setting("texture_scale", "2x")
setting("texture_scale_algo", if light then "mmpx" else "xbrz")
setting("aa_mode", if light or prism then "off" else "msaa_2x")
setting("post_aa", if prism then "smaa" else "off")
if not light then
    setting("motion_interpolation", not qol)
end
setting("color_24bit", true)
setting("chroma_smooth", true)
setting("dither", if light then "auto" else "deband")
setting("display_effect", if light then "off" elseif prism then "cool_shadows" else "selective_glow")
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
    print("[glow]")
    print("colors = [" .. table.concat(colors, ", ") .. "]")
elseif profile == "hd" then
    print("[glow]")
    print("colors = [0xFFE593, 0xFF8531, 0x7BEFFF]")
end
