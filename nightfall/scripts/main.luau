--!strict
-- The same seed gives the same opening choices. The engine resolves each victory.
local profile, seedText, charmText, mode = ...
assert(mode == nil or mode == "last-light", "Optional fourth argument must be last-light")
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
if mode ~= "last-light" then
    print([[
story_hints = [
    "Swift Fang  1-2 rounds (+8 EXP +4 Z)",
    "Hold Fast  no fallen (+5 EXP +8 Z)",
    "Red Thread  any wounded (+6 EXP +6 Z)",
    "Third Bell  3-5 rounds (+9 EXP +5 Z)",
    "Dawn Guard  all above half (+4 EXP +12 Z)",
    "Long Watch  4+ rounds (+7 EXP +10 Z)",
]
]])
end
print([[
victory_script = """
--!strict
type Win = {
    seed: number, area: number, battle_count: number, turns: number,
    wounded: number, fallen: number,
}

return function(win: Win): (number, number)
    local exp, cash = 0, 0
    -- Last Light rewards a narrow escape with the whole party alive.
    if win.wounded > 0 and win.fallen == 0 then
        exp, cash = 5 * win.wounded, 3
    end]])
if mode ~= "last-light" then
    print([[
    -- The first command and the result screen see the same saved counter.
    local pact = (win.seed + 5 * win.area + win.battle_count) % 6
    if pact == 0 and win.turns >= 1 and win.turns <= 2 then
        return exp + 8, cash + 4
    elseif pact == 1 and win.fallen == 0 then
        return exp + 5, cash + 8
    elseif pact == 2 and win.wounded > 0 then
        return exp + 6, cash + 6
    elseif pact == 3 and win.turns >= 3 and win.turns <= 5 then
        return exp + 9, cash + 5
    elseif pact == 4 and win.wounded == 0 and win.fallen == 0 then
        return exp + 4, cash + 12
    elseif pact == 5 and win.turns >= 4 then
        return exp + 7, cash + 10
    end]])
end
print([[
    return exp, cash
end
"""

[video]
internal_res = 2
aspect = "display"
widescreen = "16_9"
texture_scale = "2x"
texture_scale_algo = "mmpx"
display_effect = "cool_shadows"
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
