--!strict
-- Generate a native Enhanced config. No script runs inside the game.
local args: {string} = {...}
local profile = args[1]
assert(#args == 1 and (profile == "hd" or profile == "light" or profile == "prism"),
    "Choose hd, light or prism")

local light = profile == "light"
local prism = profile == "prism"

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
    setting("motion_interpolation", true)
end
setting("color_24bit", true)
setting("chroma_smooth", true)
setting("dither", if light then "auto" else "deband")
setting("display_effect", if light then "off" elseif prism then "cool_shadows" else "selective_glow")
setting("vsync", "auto")

if profile == "hd" then
    print("[glow]")
    print("colors = [0xFFE593, 0xFF8531, 0x7BEFFF]")
end
