local places = {
    [1] = "Back in Dauna, all grown up. Check your gear before you go deeper.",
    [3] = "Bunyan's place. Think about who could use a master before they level up.",
    [4] = "The mine's a maze. Look back at each turn so you know the way out.",
    [7] = "Stock up in McNeil. A few spare Herbs beat a long walk back.",
    [23] = "On Mt. Glaus, leave enough AP for the trip back down.",
    [26] = "At the manor, watch the patrols before you move.",
    [27] = "Check the side rooms. A grand entrance is rarely the only way in.",
    [56] = "These halls look alike. Pick a landmark before you take the next turn.",
    [82] = "Before you climb, keep a separate save to come back to.",
    [150] = "An oasis. Take your time here and check your water before leaving.",
    [189] = "Travel by night. Keep an eye on the stars and your water.",
    [193] = "Fill up on water before the desert. A wrong turn can cost us.",
}

local tips = {
    "Try Examine on an enemy with a skill you want to learn.",
    "Check the formation. Who do you want taking the next hit?",
    "Keep some AP in reserve. We can finish a weak foe with a normal attack.",
    "Check the spoils. Did we find anything worth equipping?",
}

mods.on("field.area_enter", function(area)
    mods.storage.area = area
    if area == 30 or area == 89 or area == 129 then
        game.message("Teepo - Try changing the lure before you give up on a fishing spot.")
    elseif places[area] then
        game.message("Teepo - " .. places[area])
    end
end)

mods.on("battle.end", function(result)
    if result ~= 1 then
        return
    end
    local win = game.victory()
    if win.fallen > 0 then
        game.message("Teepo - Someone went down. Check their max HP and find a place to rest.")
    elseif win.wounded > 1 then
        game.message("Teepo - More than one of us is hurting. Heal up before we move.")
    elseif win.wounded == 1 then
        game.message("Teepo - One ally's at half HP or less. Patch them up before the next fight.")
    elseif win.turns >= 6 then
        game.message("Teepo - That took a while. Focus on one target to cut down incoming attacks.")
    elseif win.battle_count % 3 == 0 then
        game.message("Teepo - " .. tips[mods.rng(1, #tips)])
    end
end)
