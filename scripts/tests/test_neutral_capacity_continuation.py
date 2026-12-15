"""Pure plan binding for resuming an already published capacity fork."""
from pathlib import Path
import runpy
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
FORK = runpy.run_path(str(SCRIPTS / "fork-neutral-world-capacity.py"))


class NeutralCapacityContinuation(unittest.TestCase):
    def test_capacity_continuation_plan_pins_exact_members_and_immediate_parent(self):
        members = {"navigation": b"vacant", "admission": b"closed"}
        policy = {"schema": FORK["PLAN_V1"], "layout": FORK["EAST"], "review_sha256": "1" * 64, "operators": {"navigation": "2" * 64, "admission": "3" * 64}}
        evidence = {"navigation_tick": 40, "admission_tick": 0, "admission_revision": 1}
        encoded = FORK["envelope"](policy, members, evidence)
        pin = FORK["sha"](encoded)
        planned, inputs, checked = FORK["continuation_plan"](encoded, pin, policy)
        self.assertEqual(inputs, members)
        self.assertEqual(checked, evidence)
        self.assertEqual(planned["parent_sha256"], pin)
        self.assertEqual(planned["members"], FORK["member_pins"](members))
        self.assertEqual(planned["elapsed_input_ms_per_operator"], {"navigation": 100, "admission": 1000})
        self.assertEqual((planned["regional_layout"], planned["generation"]), ("v0.4.126-east", 1))
        self.assertFalse(planned["shared_live_state"] or planned["world_state_migrated"])
        with self.assertRaises(ValueError):
            FORK["continuation_plan"](encoded, "0" * 64, policy)
        with self.assertRaises(ValueError):
            FORK["continuation_plan"](encoded, pin, policy | {"review_sha256": "4" * 64})
        corrupted = encoded[:-1] + b"X"
        with self.assertRaises(ValueError):
            FORK["continuation_plan"](corrupted, FORK["sha"](corrupted), policy)

    def test_explicit_capacity_selector_refuses_other_geometry_and_cross_contract_envelopes(self):
        base, east = FORK["TOOLS"]["LAYOUT"], FORK["EAST"]
        select = FORK["select_policy"]
        self.assertEqual(select({"layout": east}, None, None), (east, "market-east", FORK["PLAN_V1"]))
        self.assertEqual(select({}, "base", "clinic"), (base, "clinic", FORK["PLAN_V2"]))
        self.assertEqual(select({"layout": east}, "east", "clinic"), (east, "clinic", FORK["PLAN_V2"]))
        for review, geometry, target in (({}, None, None), ({}, "east", "clinic"),
                ({}, "base", "market-east"), ({}, "base", "park"), ({}, None, "clinic"),
                ({"layout": east}, "east", None)):
            with self.assertRaises(ValueError):
                select(review, geometry, target)
        policy = {"schema": FORK["PLAN_V2"], "layout": base, "review_sha256": "1" * 64,
                  "operators": {"navigation": "2" * 64, "admission": "3" * 64}}
        evidence = {"navigation_tick": 40, "admission_tick": 0, "admission_revision": 1}
        members = {"navigation": b"nav", "admission": b"adm"}
        encoded = FORK["envelope"](policy, members, evidence)
        self.assertIn(b'"schema":"simumonde-neutral-capacity-fork-v2"', encoded)
        continued, _, _ = FORK["continuation_plan"](encoded, FORK["sha"](encoded), policy)
        self.assertNotIn("regional_layout", continued)
        with self.assertRaises(ValueError):
            FORK["unpack"](encoded, policy | {"schema": FORK["PLAN_V1"]})
