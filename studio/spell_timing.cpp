// Disposable Linux survey probe, compiled with the game module's own record definitions.
#include "battle/records.h"

#include <cstdio>
#include <cstdlib>
#include <dlfcn.h>
#include <memory>

extern "C" void ObserveActionTick(unsigned tick)
{
    static const auto begin = std::strtoul(std::getenv("BOF3_SPELL_BEGIN"), nullptr, 10);
    static unsigned previous = 0;
    if (tick < begin || tick == previous)
    {
        return;
    }
    previous = tick;

    // RTLD_NOLOAD ensures these are the records used by the running module.
    static void* module = dlopen(std::getenv("BOF3_TIMING_MODULE"), RTLD_LAZY | RTLD_NOLOAD);
    static const auto* battle =
        static_cast<const BattleState*>(module ? dlsym(module, "g_Battle") : nullptr);
    static const auto* effects = static_cast<const BattleEffect*>(
        module ? dlsym(module, "g_BattleEffects__emi_battle_battle_03") : nullptr);
    static const std::unique_ptr<std::FILE, int (*)(std::FILE*)> output(
        std::fopen(std::getenv("BOF3_ACTION_TRACE"), "w"), std::fclose);
    if (!battle || !effects || !output)
    {
        return;
    }

    auto* file = output.get();
    const auto& phase = battle->phase;
    std::fprintf(file, "%u %d %d %d %d %d %d %d %d %d %d", tick, phase.mode, phase.step,
                 phase.sub_step, battle->ui_step, battle->flags, battle->turn_cursor,
                 battle->active_battler, battle->action_type, battle->action_id,
                 battle->pending_slot_flags);
    for (int i = 0; i < BATTLE_EFFECT_COUNT; ++i)
    {
        const auto& effect = effects[i];
        if (effect.header.flags & 1)
        {
            std::fprintf(file, " %d:%d:%d", i, effect.slot_mode, effect.effect_type);
        }
    }
    std::fputc('\n', file);
}
