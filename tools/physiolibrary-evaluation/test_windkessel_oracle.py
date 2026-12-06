"""Portable independent integration and refusal checks for the fixed oracle."""
from fractions import Fraction
from hashlib import sha256
import math
import unittest

import verify_windkessel_oracle as verifier
import windkessel_oracle as oracle

FMU, DIRECT = "d" * 64, "e" * 64


def wire(mode, *, native=False, changed=0.):
    lines = ([
        f"simumonde-windkessel-native-wire-v1\tPhysiolibrary-3.0.0\t{FMU}\t{verifier.SCOPE}",
        f"setting\t{mode}\t{verifier.MODES[mode]}",
    ] if native else [
        f"simumonde-windkessel-direct-wire-v1\t{DIRECT}\t{FMU}\t{verifier.SCOPE}"
    ]) + [verifier.UNITS.decode("ascii")]
    for time, p, q, i, o in oracle.observation_grid():
        d = changed if time == 2420 else 0
        lines.append(f"sample\t{time}\t{p+d:.17g}\t{q+oracle.DRAIN_CONDUCTANCE*d:.17g}\t{i+d:.17g}\t{o:.17g}")
    return ("\n".join(lines + [verifier.END.decode("ascii")]) + "\n").encode("ascii")


def check(direct, fmi, mode="known-phase", **kwargs):
    return verifier.verify(direct, fmi, kwargs.get("direct_digest", sha256(direct).hexdigest()),
                           kwargs.get("fmi_digest", sha256(fmi).hexdigest()), FMU, DIRECT, mode)


class WindkesselOracle(unittest.TestCase):
    def test_closed_form_has_unforced_decay_and_exact_initial_volume(self):
        p, q, i, o = oracle.sample(Fraction(0))
        self.assertAlmostEqual(p * oracle.COMPLIANCE + oracle.V0, oracle.V_INITIAL, places=16)
        self.assertAlmostEqual(q, oracle.DRAIN_CONDUCTANCE * p, places=16)
        self.assertAlmostEqual(i - o, p, places=10)
        before = Fraction(7, 100)
        partial = oracle.sample(before)[0]
        self.assertAlmostEqual(partial, p * math.exp(-oracle.DECAY * float(before)), places=9)
        self.assertEqual(len(oracle.observation_grid()), 251)
        for t in (Fraction(-1), Fraction(51, 10), 0):
            with self.assertRaises(ValueError):
                oracle.sample(t)

    def test_closed_form_agrees_with_independent_rk4_mass_balance(self):
        def flow(t):
            phase = t % (5 / 6) - 0.07
            return 0.000424 * math.sin(phase * 3 * math.pi) if 0 < phase < 1 / 3 else 0.

        def rhs(t, volume):
            return flow(t) - (volume - oracle.V0) * oracle.DRAIN_CONDUCTANCE / oracle.COMPLIANCE

        # Independently integrate volume, not pressure or a pulse convolution.
        v, h, maximum = oracle.V_INITIAL, 1 / 20_000, 0.
        for n in range(100_001):
            if n % 400 == 0:
                reference = oracle.sample(Fraction(n, 20_000))[0]
                maximum = max(maximum, abs((v - oracle.V0) / oracle.COMPLIANCE - reference))
            if n < 100_000:
                t = n * h
                u = rhs(t, v)
                a = rhs(t + h / 2, v + h * u / 2)
                b = rhs(t + h / 2, v + h * a / 2)
                c = rhs(t + h, v + h * b)
                v += h * (u + 2 * a + 2 * b + c) / 6
        self.assertLess(maximum, 6e-5)

    def test_rejects_shared_bias_even_when_both_transports_agree(self):
        baseline, native = wire("known-phase"), wire("known-phase", native=True)
        proof = check(baseline, native)
        self.assertTrue(proof["accepted"])
        self.assertFalse(proof["runtime_executed"])
        self.assertTrue(proof["does_not_check_inertial_branch"])
        bad1 = wire("known-phase", changed=1.1)
        bad2 = wire("known-phase", native=True, changed=1.1)
        self.assertNotEqual(bad2, native)
        self.assertEqual(bad1.splitlines()[-131], bad2.splitlines()[-131])
        result = check(bad1, bad2)
        self.assertFalse(result["accepted"])
        self.assertFalse(result["direct"]["gauge_pressure_Pa"]["passes"])
        self.assertEqual(result["fmi"]["inlet_absolute_Pa"]["at_elapsed_ms"], 2420)

    def test_rejects_wrong_digests_mode_grid_and_nonfinite_observations(self):
        direct = wire("known-phase")
        good = wire("known-phase", native=True)
        for bad in (good.replace(b"sample\t2420", b"sample\t2421"),
                    good.replace(b"5034", b"5035"),
                    good.replace(b"\t101325\n", b"\tnan\n"),
                    good.replace(FMU.encode(), DIRECT.encode())):
            with self.assertRaises(ValueError):
                check(direct, bad)
        with self.assertRaises(ValueError):
            check(direct, good, mode="uniform-fine")
        with self.assertRaises(ValueError):
            check(direct, good, direct_digest="b" * 64)


if __name__ == "__main__":
    unittest.main()
