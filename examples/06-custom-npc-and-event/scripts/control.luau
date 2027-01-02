--!strict
-- Registers a Dev Room station, a console command, and a custom event listener.

local EVENT_NAME: string = "starter.blessing"

local function apply_blessing(source: string): ()
    game.party.heal()
    mod.emit(EVENT_NAME, source)
end

mod.on_custom(EVENT_NAME, function(payload: CustomPayload): ()
    local label: string = if type(payload) == "string" then payload else "station"
    ui.toast("Party healed via " .. label, "success")
end)

ui.dev_room.add_station({
    id = "starter_mentor",
    x = 0,
    y = 0,
    label = "Starter Mentor",
    detail = "Restore party HP and AP.",
}, function(): boolean?
    apply_blessing("Dev Room")
    return nil
end)

commands.add_command("bless", "Restore party HP and AP", function(_cmd: CommandInvocation): string?
    apply_blessing("console")
    return "Party restored."
end)

return {}
