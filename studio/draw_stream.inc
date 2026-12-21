// Included inside frontend::gpu_detail by studio.rendering.spell_survey.observer in a
// disposable build. Observe the same runs, UV rectangles and palette as the
// GPU, before either upscaling or replacement pixels reach the framebuffer.
// The sampled VRAM image also includes GPU-produced surfaces, which are missing
// from the upload shadow. Only read it for runs the texture cache could not bind.
std::uint16_t PackRgbaPixelToRgb5551(const std::uint8_t*) noexcept;

static std::span<const std::uint16_t> SampledVram()
{
    static std::vector<std::uint8_t> rgba(kVramBytes);
    static std::vector<std::uint16_t> words(kVramPixels);
    if (!DownloadTextureRegion(ActiveGpu().targets.vram_sample.Get(), 0, 0,
                               kVramWidth, kVramHeight, rgba.data()))
    {
        return {};
    }
    for (std::size_t n = 0; n < words.size(); ++n)
    {
        words[n] = PackRgbaPixelToRgb5551(rgba.data() + n * kRgbaBytesPerPixel);
    }
    return words;
}

struct StreamPage
{
    std::uint16_t page;
    std::uint16_t clut;
    SDL_Rect rect;
    std::uint64_t key;
};

static std::uint16_t StreamClut(const GpuVertex& v)
{
    // Direct RGB5551 polygons carry unrelated values in the unused CLUT field.
    return (v.tpage & 0x100U) ? 0U : v.clut;
}

static SDL_Rect StreamBounds(const GpuVertex& v)
{
    const auto& batch = ActiveGpu().batch;
    int x0 = 255, y0 = 255, x1 = 0, y1 = 0;
    for (std::size_t i = 0; i + kTriIndices <= batch.index_count; i += kTriIndices)
    {
        const auto& other = batch.vertices[batch.indices[i]];
        if ((other.tpage & (kTpageNoTextureBit | 0x19FU)) != (v.tpage & 0x19FU) ||
            StreamClut(other) != StreamClut(v))
        {
            continue;
        }
        x0 = std::min<int>(x0, other.u_min);
        x1 = std::max<int>(x1, other.u_max);
        y0 = std::min<int>(y0, other.v_min);
        y1 = std::max<int>(y1, other.v_max);
    }
    // Wrapped texture coordinates must retain the full repeating axis.
    if (x0 < 0 || x1 > 255 || x1 < x0)
    {
        x0 = 0;
        x1 = 255;
    }
    if (y0 < 0 || y1 > 255 || y1 < y0)
    {
        y0 = 0;
        y1 = 255;
    }
    return {x0, y0, x1 - x0 + 1, y1 - y0 + 1};
}

static std::uint64_t StreamTexture(const GpuVertex& v, const SDL_Rect& rect,
                                    std::span<const std::uint16_t> words,
                                    const std::filesystem::path* output = nullptr)
{
    auto& gpu = ActiveGpu();
    static std::vector<std::uint32_t> pixels;
    pixels.resize(static_cast<std::size_t>(rect.w * rect.h));
    gpu.decode_psx_fn(words, (v.tpage & 15U) * 64U, (v.tpage & 16U) * 16U,
                      std::min((v.tpage >> 7U) & 3U, 2U), v.clut, rect.x, rect.y,
                      rect.w, rect.h, pixels);
    const auto key = core::Fnv1a64({reinterpret_cast<const std::uint8_t*>(pixels.data()),
                                     pixels.size() * sizeof(pixels[0])});
    if (output)
    {
        // A temporary page is a replay input, never a permanent replacement target.
        const auto file = core::OpenFile(*output / std::format("{}x{}-{:016x}.bin", rect.w, rect.h, key), "wb");
        if (!file || std::fwrite(pixels.data(), sizeof(pixels[0]), pixels.size(), file.get()) != pixels.size())
        {
            return 0;
        }
    }
    return key;
}

struct SampledPages
{
    std::span<const std::uint16_t> words;
    std::vector<StreamPage> pages;

    StreamPage Lookup(const GpuVertex& v, const std::filesystem::path& folder)
    {
        const auto page = static_cast<std::uint16_t>(v.tpage & 0x19FU);
        const auto clut = StreamClut(v);
        for (const auto& entry : pages)
        {
            if (entry.page == page && entry.clut == clut)
            {
                return entry;
            }
        }
        if (pages.empty())
        {
            words = SampledVram();
        }
        const auto rect = StreamBounds(v);
        const auto key = words.empty() ? 0ULL : StreamTexture(v, rect, words, &folder);
        pages.push_back({page, clut, rect, key});
        return pages.back();
    }
};

static void ObserveStream(bool scaled)
{
    static const std::filesystem::path folder(core::GetEnv("XDG_CONFIG_HOME"));
    static const auto file = core::OpenFile(folder / "triangles.bin", "wb");
    static const auto start = []()
    {
        const auto config = core::OpenFile(folder / "begin.bin", "rb");
        std::uint16_t begin = 0;
        return config && std::fread(&begin, sizeof(begin), 1, config.get()) == 1 ? begin : 65535;
    }();
    const auto tick = CurrentVideoTick();
    if (!file || tick < static_cast<unsigned>(start))
    {
        return;
    }
    const auto& gpu = ActiveGpu();
    const auto& batch = gpu.batch;
    const auto& clip = batch.scissor;
    // Battle frames alternate between two 320 x 240 buffers. Do not mix
    // offscreen sprite construction in the rest of VRAM into these layers.
    const int top = (clip.y / 240) * 240;
    if (top >= 480 || clip.x + clip.w > 320 || clip.y + clip.h > top + 240)
    {
        return;
    }
    std::size_t run_index = 0;
    SDL_Rect run_rect{};
    std::uint64_t run_key = 0;
    SampledPages sampled;
    for (std::size_t i = 0; i + kTriIndices <= batch.index_count; i += kTriIndices)
    {
        const auto& v = batch.vertices[batch.indices[i]];
        const bool changed = scaled && run_index < batch.batch_tex_runs.size() &&
                             batch.batch_tex_runs[run_index].first_index == i;
        if (changed)
        {
            const auto& run = batch.batch_tex_runs[run_index++];
            run_rect = run.tex ? run.texel_rect : SDL_Rect{};
            run_key = 0;
        }
        // Exclude the text and terrain pages. A run can combine flat polygons
        // from several pages, so apply this test to each triangle.
        const auto page = v.tpage & 31U;
        if (!(v.tpage & kTpageNoTextureBit) && page >= 15U && page < 28U)
        {
            continue;
        }
        if (changed && run_rect.w > 0)
        {
            run_key = StreamTexture(v, run_rect, gpu.targets.rgb24_shadow);
        }
        auto rect = run_rect;
        auto key = run_key;
        auto clut = v.clut;
        const bool sampled_page = key == 0 && !(v.tpage & kTpageNoTextureBit) &&
                                  v.twin == kDefaultTwin && gpu.decode_psx_fn != nullptr;
        if (sampled_page)
        {
            const auto entry = sampled.Lookup(v, folder);
            rect = entry.rect;
            key = entry.key;
            clut = entry.clut;
        }
        // 36 little-endian halfwords per triangle, preserving draw order.
        std::array<std::uint16_t, 36> row{
            static_cast<std::uint16_t>(tick), v.tpage, clut,
            static_cast<std::uint16_t>((v.a == kSemiAlpha ? 1U : 0U) | (sampled_page ? 2U : 0U)),
            static_cast<std::uint16_t>(rect.x), static_cast<std::uint16_t>(rect.y),
            static_cast<std::uint16_t>(rect.w), static_cast<std::uint16_t>(rect.h),
            static_cast<std::uint16_t>(clip.x), static_cast<std::uint16_t>(clip.y - top),
            static_cast<std::uint16_t>(clip.w), static_cast<std::uint16_t>(clip.h)};
        std::memcpy(&row[12], &key, sizeof(key));
        std::memcpy(&row[16], &v.twin, sizeof(v.twin));
        for (std::size_t j = 0; j < kTriIndices; ++j)
        {
            const auto& p = batch.vertices[batch.indices[i + j]];
            auto* dst = &row[18 + 6 * j];
            dst[0] = static_cast<std::uint16_t>(p.x + gpu.draw_offset_x);
            dst[1] = static_cast<std::uint16_t>(p.y + gpu.draw_offset_y - top);
            dst[2] = static_cast<std::uint16_t>(p.u);
            dst[3] = static_cast<std::uint16_t>(p.v);
            dst[4] = static_cast<std::uint16_t>(p.r | (p.g << 8U));
            dst[5] = p.b;
        }
        std::fwrite(row.data(), sizeof(row[0]), row.size(), file.get());
    }
}
