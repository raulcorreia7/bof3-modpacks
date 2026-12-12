--!strict
local profile = ...
assert(profile == "teepo", "Choose teepo")
print([[
[young]
scout = "Let's pick off the weak one!"
critical = "Quick! Heal before they swing!"
fallen = "Hey! Get our friend back up!"

[adult]
scout = "One less foe means one less strike."
critical = "Guard the wounded. Buy a turn to heal."
fallen = "Bring them back. We leave together."]])
