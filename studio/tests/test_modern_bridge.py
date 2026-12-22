"""Unit tests for the modern deduplicated workspace and chaiNNer bridge."""

import json
import tempfile
import unittest
from pathlib import Path

from studio import modern_bridge


class ModernBridgeTest(unittest.TestCase):
    def test_dedup_roundtrip_and_savings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            index: dict[str, object] = {
                "schema": modern_bridge.WORKSPACE_SCHEMA,
                "assets": {},
            }
            modern_bridge.put_asset(
                root, index, "textures/a.png", "texture", b"same-bytes"
            )
            modern_bridge.put_asset(
                root, index, "textures/b.png", "texture", b"same-bytes"
            )
            modern_bridge.put_asset(
                root, index, "textures/c.png", "texture", b"other-bytes"
            )
            out = modern_bridge.write_dedup_index(root, index)

            reloaded = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(reloaded["schema"], 1)
            stats = modern_bridge.dedup_stats(reloaded)
            self.assertEqual(stats["logical_assets"], 3)
            self.assertEqual(stats["unique_blobs"], 2)
            self.assertEqual(stats["saved_bytes"], len(b"same-bytes"))

    def test_chainner_template_shape(self) -> None:
        chn = modern_bridge.chainner_template("upscale", "in/", "out/", "model.pth")
        content = chn["content"]
        self.assertIsInstance(content, dict)
        self.assertEqual(len(content["nodes"]), 3)


if __name__ == "__main__":
    unittest.main()
