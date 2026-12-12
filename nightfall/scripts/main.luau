--!strict
-- The same seed gives the same opening choices. The engine resolves each victory.
local profile, seedText, charmText = ...
local seed = tonumber(seedText or "42")
assert(seed and seed >= 1 and seed <= 2147483647 and seed % 1 == 0, "Invalid seed")
local paths: {[string]: number} = { ash = 0, gilt = 1, hollow = 2 }
local path = paths[profile]
local random = bit32.bxor(seed, 0x9e3779b9)
local function draw(limit: number): number
    random = bit32.bxor(random, bit32.lshift(random, 13))
    random = bit32.bxor(random, bit32.rshift(random, 17))
    random = bit32.bxor(random, bit32.lshift(random, 5))
    return random % limit
end
if profile == "eclipse" then
    path = draw(3)
end
assert(path ~= nil, "Choose ash, gilt, hollow or eclipse")
local charm = if charmText then tonumber(charmText) else if profile == "eclipse" then draw(3) + 1 else path + 1
assert(charm and charm >= 0 and charm <= 3 and charm % 1 == 0, "Invalid charm")

print("[expedition]")
print("seed = " .. tostring(seed))
print("path = " .. tostring(path))
print("charm = " .. tostring(charm))
local soul = if profile == "eclipse" then draw(3) + 1 else path + 1
local weapon = if profile == "eclipse" then draw(3) + 1 else path + 1
print("combat = true")
print("hunt = true")
print("soul = " .. tostring(soul))
print("weapon = " .. tostring(weapon))
print([[
victory_script = """
--!strict
-- Last Light rewards a narrow escape with the whole party alive.
return function(win: {wounded: number, fallen: number}): (number, number)
    if win.wounded > 0 and win.fallen == 0 then
        return 5 * win.wounded, 3
    end
    return 0, 0
end
"""

[video]
internal_res = 2
aspect = "display"
widescreen = "16_9"
texture_scale = "2x"
texture_scale_algo = "mmpx"
display_effect = "nightfall"
present_shader = "sharp_bilinear"
color_24bit = true
chroma_smooth = true
flash_reduction = true
[audio]
pause_on_focus_loss = true
[gameplay]
rewind_enabled = false
mute_fast_forward = true
fast_forward_speed = 3]])
