--!strict
-- Stage 1 data patch: runs before control scripts and updates base table rows.

data.apply({
    { table = "spells", id = 2, fields = { cost = 1, power = 80 } },
    { table = "items", id = 3, fields = { price = 10 } },
})

return {}
