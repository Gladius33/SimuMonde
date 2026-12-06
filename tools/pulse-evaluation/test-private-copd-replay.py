"""Contract checks use synthetic protocol messages, not native checkpoints."""
import runpy
import sys
import tempfile
import unittest
from pathlib import Path


HERE=Path(__file__).resolve().parent
S=runpy.run_path(str(HERE/"verify-private-copd-replay.py"))
MATRIX=(HERE/"fixtures/copd-private-replay-fictional.tsv").read_bytes()


class PrivateCopdReplay(unittest.TestCase):
    def test_private_copd_matrix_pins_each_authored_grid_and_initial_profile(self):
        cases=S["parse_matrix"](MATRIX)
        self.assertEqual(len(cases),4)
        self.assertEqual(len({case.binding for case in cases}),4)
        self.assertEqual([case.cut for case in cases],[10000,20000,11500,21200])
        for bad in (MATRIX.replace(b"1000\t10000",b"1000\t1000",1),
                    MATRIX.replace(b"case-02",b"case-01",1),
                    MATRIX.replace(b"0.10",b"NaN",1),
                    MATRIX.replace(b"0.35",b"0.01",1)):
            with self.assertRaises(ValueError):
                S["parse_matrix"](bad)

    def test_private_copd_capture_frame_rejects_mismatched_case_or_length(self):
        case=S["parse_matrix"](MATRIX)[0]
        def frame(binding,a,b,rest):
            return f"simumonde-native-copd-private-frame-v1\t{binding}\t{a}\t{b}\n".encode()+rest
        valid=frame(case.binding,4,4,b"textdata")
        self.assertEqual(S["frame"](valid,case.binding),(b"text",b"data"))
        for bad in (frame("a"*64,4,4,b"textdata"),frame(case.binding,4,5,b"textdata"),
                    frame(case.binding,4,4,b"textdata!"),frame(case.binding,4,8388609,b"textdata")):
            with self.assertRaises(ValueError):
                S["frame"](bad,case.binding)

    def test_private_copd_worker_does_not_change_default_stream_envelope(self):
        raw=b"x"*40000
        with tempfile.TemporaryDirectory() as work:
            args=[sys.executable,"-c","import sys; sys.stdout.buffer.write(sys.stdin.buffer.read())"]
            env={"LC_ALL":"C","HOME":work}
            worker=S["collect_worker"]
            with self.assertRaisesRegex(ValueError,"resource bound"):
                worker(args,cwd=work,input=raw,env=env,timeout=10,output_limit=40000)
            self.assertEqual(worker(args,cwd=work,input=raw,env=env,timeout=10,output_limit=40000,
                                    private_checkpoint=True),raw)


if __name__=="__main__":
    unittest.main()
