import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

from study_inputs import NativeWindowRefusal, WINDOW_FAILURE_FRAMES, collect_worker


class BoundedNativeWorkerTest(unittest.TestCase):
    def invoke(self, script, cwd, timeout=5., output_limit=1024, window_error_frame=False):
        return collect_worker([sys.executable,"-B","-c",script],cwd=cwd,input=b"request",
                              env=os.environ.copy(),timeout=timeout,output_limit=output_limit,
                              window_error_frame=window_error_frame)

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

    @unittest.skipUnless(os.name == "posix", "POSIX process groups")
    def test_worker_group_signal_permission_error_preserves_failure_and_reaps_child(self):
        code = ("import pathlib,os,sys,time; sys.stdin.buffer.read(); "
                "pathlib.Path('worker').write_text(str(os.getpid())); "
                "sys.stderr.buffer.write(b'x'*8193); sys.stderr.flush(); time.sleep(20)")
        with tempfile.TemporaryDirectory() as work:
            with patch("study_inputs.os.killpg", side_effect=PermissionError) as signal_group:
                with self.assertRaisesRegex(ValueError, "worker stderr failed or exceeded"):
                    self.invoke(code,work)
            pid = int((Path(work)/"worker").read_text())
            signal_group.assert_called_once()
            self.assertEqual(signal_group.call_args.args[0], pid)
            with self.assertRaises(ProcessLookupError):
                os.kill(pid, 0)

    def test_worker_teardown_wait_error_does_not_replace_primary_refusal(self):
        real_wait = subprocess.Popen.wait
        stopped = []

        def wait(proc, timeout=None):
            if timeout == 2:
                stopped.append(proc)
                raise ChildProcessError("worker wait became unavailable")
            return real_wait(proc, timeout=timeout)

        # Cause a local output-limit refusal. Injection affects only the
        # cleanup phase; always reap the actual test worker afterward.
        script = ("import sys,time; sys.stdin.buffer.read(); "
                  "sys.stdout.buffer.write(b'x'*8193); sys.stdout.flush(); time.sleep(20)")
        with tempfile.TemporaryDirectory() as work:
            try:
                with patch.object(subprocess.Popen, "wait", wait):
                    with self.assertRaisesRegex(ValueError, "worker stdout failed or exceeded"):
                        self.invoke(script, work)
                self.assertEqual(len(stopped), 1)
            finally:
                for proc in stopped:
                    real_wait(proc, timeout=5)

    def test_native_window_failure_requires_single_allowlisted_frame_and_no_output(self):
        def script(frame, code=2, stdout=b""):
            return ("import sys; sys.stdin.buffer.read(); "
                    f"sys.stdout.buffer.write({stdout!r}); sys.stderr.buffer.write({frame!r}); sys.exit({code})")

        with tempfile.TemporaryDirectory() as work:
            for frame,(known,message) in WINDOW_FAILURE_FRAMES.items():
                with self.assertRaises(NativeWindowRefusal) as failure:
                    self.invoke(script(frame),work,window_error_frame=True)
                self.assertEqual((failure.exception.code,str(failure.exception)), (known,message))
            good=next(iter(WINDOW_FAILURE_FRAMES))
            for bad, enabled in ((script(good),False), (script(good,7),True),
                                 (script(good,stdout=b"secret-partial"),True),
                                 (script(good+b"secret-path\n"),True),
                                 (script(good.replace(b"deadline",b"unknown")),True),
                                 (script(good+good),True)):
                with self.assertRaisesRegex(ValueError,"^native study did not complete$") as failure:
                    self.invoke(bad,work,window_error_frame=enabled)
                self.assertNotIsInstance(failure.exception,NativeWindowRefusal)
                self.assertNotIn("secret",str(failure.exception))

    @unittest.skipUnless(os.name == "posix", "POSIX process groups")
    def test_denied_group_cleanup_preserves_the_allowlisted_worker_frame(self):
        frame, (expected, message) = next(iter(WINDOW_FAILURE_FRAMES.items()))
        code = ("import sys; sys.stdin.buffer.read(); "
                f"sys.stderr.buffer.write({frame!r}); sys.exit(2)")
        with tempfile.TemporaryDirectory() as work:
            with patch("study_inputs.os.killpg", side_effect=PermissionError) as signal_group:
                with self.assertRaises(NativeWindowRefusal) as failure:
                    self.invoke(code, work, window_error_frame=True)
            signal_group.assert_called_once()
            self.assertEqual((failure.exception.code, str(failure.exception)), (expected, message))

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
