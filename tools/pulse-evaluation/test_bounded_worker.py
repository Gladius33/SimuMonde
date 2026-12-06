import os
from pathlib import Path
import sys
import tempfile
import time
import unittest

from study_inputs import collect_worker


class BoundedNativeWorkerTest(unittest.TestCase):
    def invoke(self, script, cwd, timeout=5., output_limit=1024):
        return collect_worker([sys.executable,"-B","-c",script],cwd=cwd,input=b"request",
                              env=os.environ.copy(),timeout=timeout,output_limit=output_limit)

    def test_native_worker_keeps_unambiguous_complete_output_and_rejects_oversize(self):
        with tempfile.TemporaryDirectory() as work:
            self.assertEqual(self.invoke("import sys; sys.stdout.buffer.write(sys.stdin.buffer.read())",work),
                             b"request")
            for fd in ("stdout","stderr"):
                code = f"import sys; sys.stdin.buffer.read(); sys.{fd}.buffer.write(b'x'*8193); sys.{fd}.flush()"
                with self.assertRaisesRegex(ValueError, f"worker {fd} failed or exceeded"):
                    self.invoke(code,work)
            with self.assertRaisesRegex(ValueError,"native study did not complete"):
                self.invoke("import sys; sys.stdin.buffer.read(); print('partial'); sys.exit(7)",work)

    @unittest.skipUnless(sys.platform.startswith("linux") and Path("/proc").is_dir(),"Linux process group")
    def test_native_deadline_stops_descendants_holding_the_output_pipe(self):
        with tempfile.TemporaryDirectory() as work:
            code = ("import pathlib,subprocess,sys,time; sys.stdin.buffer.read();"
                    "c=subprocess.Popen([sys.executable,'-c','import time; time.sleep(60)']);"
                    "pathlib.Path('child').write_text(str(c.pid));time.sleep(60)")
            started = time.monotonic()
            with self.assertRaisesRegex(ValueError,"native worker deadline exceeded"):
                self.invoke(code,work,timeout=1.5)
            self.assertLess(time.monotonic()-started,5)
            pid = (Path(work)/"child").read_text()
            status = Path("/proc")/pid/"status"
            for _ in range(50):
                try:
                    body = status.read_text()
                    if any(line.startswith("State:") and "Z" in line.split() for line in body.splitlines()):
                        break
                except FileNotFoundError:
                    break
                time.sleep(.02)
            else:
                self.fail("worker descendant still alive after timeout")


if __name__ == "__main__":
    unittest.main()
