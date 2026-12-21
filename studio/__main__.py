"""Run a stage of the local asset pipeline."""

import argparse
import sys
from importlib import import_module

MODULES = {
    "Project": (
        "project",
        "pipeline",
        "project.seed",
        "project.base",
        "project.supplement",
        "project.extra",
        "project.game_data",
        "project.dialogue",
        "project.bindings",
        "project.navigation",
    ),
    "Extract and index": (
        "prepare",
        "project.disc",
        "project.duplicates",
        "inventory",
        "previews",
        "sources",
        "project.interchange",
    ),
    "Texture packs": (
        "build",
        "textures",
        "extend",
        "project.regroup",
        "project.install",
        "verify",
    ),
    "Process": (
        "workflows",
        "processing.upscale",
        "revamp",
        "processing.benchmark",
        "preview",
        "import_image",
    ),
    "Characters": (
        "actors.characters",
        "actors.character_packs",
        "actors.character_sources",
        "actors.character_stage",
    ),
    "Animation": ("actors.enemies", "frames", "actors.sprites", "actors.import_sheets"),
    "Interface": (
        "artwork.typeface",
        "artwork.font_fidelity",
        "artwork.panels",
        "artwork.icon_fidelity",
        "artwork.details",
        "artwork.icons",
    ),
    "Items and portraits": (
        "artwork.items",
        "artwork.item_originals",
        "artwork.portraits",
        "artwork.portrait_study",
    ),
    "Materials": (
        "artwork.palettes",
        "brightmaps",
        "artwork.emitters",
        "artwork.lamps",
        "materials",
        "artwork.surface",
    ),
    "Spells and events": (
        "rendering.spells",
        "rendering.spell_survey",
        "rendering.spell_timing",
        "rendering.spell_draws",
        "rendering.draw_stream",
        "rendering.spell_finish",
        "rendering.casts",
        "rendering.clips",
        "rendering.cast_media",
        "rendering.effects",
    ),
    "Audio and film": (
        "audio",
        "media.music",
        "media.banks",
        "media.xa",
        "media.mastering",
        "media.audio_trials",
        "media.movies",
    ),
    "Renderer": (
        "replay",
        "rendering.fields",
        "rendering.story",
        "rendering.widescreen",
        "rendering.toggles",
        "scenes",
    ),
    "Edit and play": (
        "desktop",
        "app",
        "project.workspace",
        "project.touchup",
        "gallery",
        "serve",
        "project.mix",
        "project.subset",
        "launch",
    ),
}
STAGES = {
    label: tuple(module.rsplit(".", 1)[-1] for module in modules)
    for label, modules in MODULES.items()
}


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawTextHelpFormatter,
        epilog="\n".join(
            f"{name:22} {'  '.join(commands)}" for name, commands in STAGES.items()
        ),
    )
    parser.add_argument("stage", choices=sum(STAGES.values(), ()), metavar="STAGE")
    args = parser.parse_args(sys.argv[1:2])
    del sys.argv[1]
    sys.argv[0] = f"python -m studio {args.stage}"
    commands = {
        module.rsplit(".", 1)[-1]: module
        for modules in MODULES.values()
        for module in modules
    }
    import_module(f"studio.{commands[args.stage]}").main()


if __name__ == "__main__":
    main()
