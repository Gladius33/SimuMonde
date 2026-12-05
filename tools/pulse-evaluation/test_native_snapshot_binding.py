import unittest
from dataclasses import replace

from native_snapshot_binding import SnapshotBinding, summarize_interchange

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


    def test_interchange_never_upgrades_matching_foreign_samples_to_portability(self):
        def case(name):
            return {"profile": name, "interchange": [
                {"source": src, "destination": 1-src, "cut_ms": cut,
                 "foreign_exact_path_refused": True,
                 "foreign_diagnostic": ({"completed": False} if cut == 2 else
                                        {"completed": True, "all_values_bit_identical": cut == 1})}
                for src in (0, 1) for cut in (1, 2, 3)]}

        cases = [case("female"), case("male")]
        result = summarize_interchange(cases)
        self.assertEqual(len(result), 2)
        for row in result:
            self.assertTrue(row["exact_build_binding_required"])
            self.assertFalse(row["cross_build_equivalence_claimed"])
            self.assertEqual(row["diagnostic_counts"], {"worker-refused-or-incomplete": 2,
                "sampled-values-match-not-portability": 2, "observed-foreign-differences": 2})
        cases[0]["interchange"][0]["foreign_exact_path_refused"] = False
        with self.assertRaises(ValueError):
            summarize_interchange(cases)


if __name__ == "__main__":
    unittest.main()
