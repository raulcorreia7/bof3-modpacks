// Test-only observer for GPU AppendVertices. This file is included only by
// studio.rendering.spell_survey in a temporary build, never by the installed engine.
static void ObserveSpellDraw(const GpuVertex& v, bool semi)
{
    static const auto file = core::OpenFile(core::GetEnv("BOF3_SPELL_TRACE"), "wb");
    static const auto begin = std::strtoull(core::GetEnv("BOF3_SPELL_BEGIN"), nullptr, 10);
    static bool recorded = false;
    static bool replaced = false;
    static std::array<std::uint16_t, 128 * 256> page{};
    const auto tick = CurrentVideoTick();
    const auto depth = (v.tpage >> 7U) & 3U;
    if (!file || replaced || tick < begin || depth > 1 || (v.tpage & 31U) < 28U ||
        !EnsureRgb24Shadow())
    {
        return;
    }

    // Only the first upload belongs to this cast. Stop at a page change so
    // a later action reusing its VRAM cannot become evidence for this one.
    const auto& words = ActiveGpu().targets.rgb24_shadow;
    for (std::size_t y = 0; y < 256U; ++y)
    {
        const auto* line = words.data() + (y + 256U) * 1024U + 832U;
        auto* saved = page.data() + y * 128U;
        if (!recorded)
        {
            std::memcpy(saved, line, 256);
        }
        else if (std::memcmp(saved, line, 256) != 0)
        {
            replaced = true;
            return;
        }
    }
    if (!recorded)
    {
        std::fwrite(page.data(), sizeof(page[0]), page.size(), file.get());
        recorded = true;
    }

    // Fixed-width little-endian records, followed by up to 256 original CLUT words.
    std::array<std::uint16_t, 9 + 256> row{
        static_cast<std::uint16_t>(tick), v.tpage, v.clut,
        static_cast<std::uint16_t>(v.twin != 65535U), static_cast<std::uint16_t>(semi),
        static_cast<std::uint16_t>(v.u_min), static_cast<std::uint16_t>(v.v_min),
        static_cast<std::uint16_t>(v.u_max), static_cast<std::uint16_t>(v.v_max)};
    const std::size_t x = (v.clut & 63U) * 16U;
    const std::size_t y = (v.clut >> 6U) & 511U;
    for (std::size_t i = 0; i < (depth ? 256U : 16U); ++i)
    {
        row[9 + i] = words[y * 1024U + ((x + i) & 1023U)];
    }
    std::fwrite(row.data(), sizeof(row[0]), row.size(), file.get());
}
