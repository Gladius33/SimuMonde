"""Integration with a compiled mobility binary; see the renderer's doc."""

import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from xml.etree import ElementTree


SCRIPT = Path(__file__).resolve().parents[1] / "render-navigation-trajectory.py"
NS = {"svg": "http://www.w3.org/2000/svg"}


class Trajectory(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        binary = os.environ.get("SIMUMONDE_MOBILITY_BIN")
        if not binary:
            raise RuntimeError("set SIMUMONDE_MOBILITY_BIN to the compiled mobility binary")
        cls.frames = subprocess.run(
            [binary, "frames", "24"], check=True, stdout=subprocess.PIPE,
        ).stdout

    def render(self, frames, destination="-", *options):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "-", str(destination), *options],
            input=frames, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )

    def test_real_native_trajectories_and_repeatable_svg(self):
        svg = self.render(self.frames)
        self.assertEqual(svg.returncode, 0, svg.stderr)
        self.assertEqual(svg.stdout, self.render(self.frames).stdout)
        doc = ElementTree.fromstring(svg.stdout)
        agents = doc.findall("svg:g", NS)
        self.assertEqual([agent.attrib["id"] for agent in agents], ["agent-1", "agent-2", "agent-3", "agent-4"])
        agent_one = agents[0]
        self.assertAlmostEqual(float(agent_one.attrib["data-end-x"]) - float(agent_one.attrib["data-start-x"]), 30.0, places=3)
        self.assertEqual(agent_one.attrib["data-start-y"], agent_one.attrib["data-end-y"])
        self.assertEqual(agent_one.attrib["data-end-flags"], "2")
        self.assertEqual(len(agent_one.findall("svg:circle", NS)), 2)
        self.assertEqual(agent_one.find("svg:text", NS).text, "Agent 1")
        self.assertIn("25 frames from tick 0 to 24", doc.find("svg:desc", NS).text)

    def test_invalid_frame_after_valid_prefix_is_not_published(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "trajectory.svg"
            path.write_bytes(b"existing destination")
            duplicate = bytearray(self.frames)
            struct.pack_into("<Q", duplicate, 80 + 8, 0)
            for invalid in [self.frames[:-1], duplicate]:
                result = self.render(invalid, path)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertEqual(path.read_bytes(), b"existing destination")
                self.assertEqual(list(path.parent.iterdir()), [path])
                result = self.render(invalid)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")

    def test_selection_does_not_draw_across_missing_frames(self):
        def frame(tick, rows):
            return struct.pack("<8sQdI", b"SMRFRM01", tick, float(tick), len(rows)) + b"".join(
                struct.pack("<IffB", *row) for row in rows
            )
        observed = (
            frame(0, [(1, 0, 0, 1), (2, 0, 0, 0)])
            + frame(1, [(2, 0, 0, 0)])
            + frame(2, [(1, 8, 3, 2)])
        )
        result = self.render(observed, "-", "--agent", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        doc = ElementTree.fromstring(result.stdout)
        self.assertEqual([g.attrib["id"] for g in doc.findall("svg:g", NS)], ["agent-1"])
        path = doc.find("svg:g/svg:path", NS).attrib["d"]
        self.assertEqual(path.count("M"), 2)
        self.assertNotIn("L", path)


if __name__ == "__main__":
    unittest.main()
