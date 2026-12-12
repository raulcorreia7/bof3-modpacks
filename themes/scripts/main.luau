--!strict
-- Keep the output order stable across Luau versions.
local roles = {
    "backdrop", "rail", "card", "card_active", "border", "accent",
    "text_primary", "text_secondary", "text_muted", "danger",
}

local palettes: {[string]: {number}} = {
    lagoon = {
        0x03141C, 0x071F2A, 0x0C2A34, 0x103F49, 0x56A3AB, 0x45F3CC,
        0xF1FFFC, 0xBCE6E8, 0x95BECA, 0xFF977F,
    },
    solstice = {
        0x180D0B, 0x2C1712, 0x371E17, 0x523025, 0xCC8F67, 0xFFD063,
        0xFFFBEC, 0xF9DAB8, 0xD6B597, 0xFF9A9F,
    },
    orchid = {
        0x100D22, 0x1B1837, 0x27204B, 0x3D3162, 0xA693DE, 0xFF9AE3,
        0xFFFAFF, 0xE2D8FF, 0xB8B8E2, 0xFFAB86,
    },
    christmas = {
        0x071510, 0x10241B, 0x163427, 0x214735, 0x66A890, 0x92F0B0,
        0xFFF9E9, 0xD5EDDA, 0xADD1BA, 0xFF9A9F,
    },
    ["30th-anniversary"] = {
        0x171020, 0x241733, 0x302142, 0x463257, 0xB7A1CC, 0xFFD476,
        0xFFFAEF, 0xEDE0FD, 0xCDBAD9, 0xFF9CB3,
    },
}

-- A row of pixels uses 0 for transparency, 1 for accent, 2 for primary text, and 3 for danger.
local emblems: {[string]: {string}} = {
    christmas = {
        "0000000000000000",
        "0000000200000200",
        "0020002220000000",
        "0000000200000000",
        "0000000100000000",
        "0000001110000000",
        "0000013111000200",
        "0000001110000000",
        "0200011111000000",
        "0000111131100000",
        "0000011111000000",
        "0000113111100000",
        "0001111111110000",
        "0000000330000020",
        "0022022222202000",
        "0000000000000000",
    },
    ["30th-anniversary"] = {
        "0000000000000000",
        "0000000110000000",
        "0001001111001000",
        "0001101111011000",
        "0001111111111000",
        "0000113113110000",
        "0000111111110000",
        "0000000000000000",
        "0000222002220000",
        "0000002002020000",
        "0000222002020000",
        "0000002002020000",
        "0000222002220000",
        "0000000000000000",
        "0000111111110000",
        "0000000000000000",
    },
}

local args: {string} = {...}
local name = args[1]
assert(#args == 1 and palettes[name], "Choose lagoon, solstice, orchid, christmas or 30th-anniversary")
local palette = palettes[name]
assert(#palette == #roles, "Each UI role needs a color")
print("[ui]")
print('style = "modern"')
for i, role in ipairs(roles) do
    print(string.format("%s = 0x%06X", role, palette[i]))
end
local emblem = emblems[name]
if emblem then
    assert(#emblem == 16, "An emblem needs 16 rows")
    for _, row in ipairs(emblem) do
        assert(#row == 16 and row:match("^[0-3]+$"), "An emblem row needs 16 pixels using digits 0 through 3")
    end
    print(string.format('emblem = "%s"', table.concat(emblem)))
end
