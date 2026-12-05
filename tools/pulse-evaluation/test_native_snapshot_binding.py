import unittest
from dataclasses import replace

from native_snapshot_binding import SnapshotBinding

SOURCE = "1" * 64
OTHER = "2" * 64
ASSETS = "3" * 64
PLAN = b"fictional-profile\t1000\n"
STATE = b"signed native bytes not decoded by the guard"


class SnapshotBindingTest(unittest.TestCase):
    def test_exact_snapshot_binding_refuses_a_foreign_build_or_changed_request(self):
        binding = SnapshotBinding.seal(STATE, SOURCE, ASSETS, PLAN)
        self.assertEqual(binding.private_bytes(SOURCE, ASSETS, PLAN), STATE)
        for build, data, plan in ((OTHER, ASSETS, PLAN), (SOURCE, OTHER, PLAN),
                                  (SOURCE, ASSETS, PLAN.replace(b"1000", b"1200"))):
            with self.subTest(build=build, data=data, plan=plan), self.assertRaises(ValueError):
                binding.private_bytes(build, data, plan)
        with self.assertRaises(ValueError):
            replace(binding, _data=b"other").private_bytes(SOURCE, ASSETS, PLAN)
        self.assertNotIn(STATE.decode(), repr(binding))

    def test_diagnostic_foreign_transfer_preserves_asset_plan_and_payload_checks(self):
        binding = SnapshotBinding.seal(STATE, SOURCE, ASSETS, PLAN)
        self.assertEqual(binding.private_bytes(OTHER, ASSETS, PLAN, foreign_audit=True), STATE)
        for build, data, plan in ((SOURCE, ASSETS, PLAN), (OTHER, OTHER, PLAN),
                                  (OTHER, ASSETS, b"different")):
            with self.subTest(build=build, data=data, plan=plan), self.assertRaises(ValueError):
                binding.private_bytes(build, data, plan, foreign_audit=True)


if __name__ == "__main__":
    unittest.main()
