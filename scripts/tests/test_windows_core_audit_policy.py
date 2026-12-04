"""Portable checks of the Windows audit's fail-closed read-only policy."""

from contextlib import contextmanager
from dataclasses import dataclass, replace
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]


@dataclass(frozen=True)
class Stamp:
    directory: bool = False
    reparse: bool = False
    device: bool = False
    links: int = 1
    size: int = 0
    identity: tuple[int, int] = (1, 0)
    version: int = 0


class AuditWindowsPolicy(unittest.TestCase):
    def setUp(self):
        self.audit = runpy.run_path(str(SCRIPTS / "audit-native-core-scenario.py"))["audit_windows"]
        self.opened = []
        self.visits = []
        self.probes = []
        self.index = {"root": {"bin", "sum", "foreign"}, "root/bin": {"tool"}}
        self.stamps = {
            "root": Stamp(directory=True, identity=(1, 1)),
            "root/bin": Stamp(directory=True, identity=(1, 2)),
            "root/bin/tool": Stamp(size=2, identity=(1, 3)),
            "root/sum": Stamp(size=1, identity=(1, 4)),
        }
        self.reads = {"root/bin/tool": b"ok", "root/sum": b"x"}
        self.changed_on_child_reopen = None
        self.open_count = {}
        self.expected = {"bin/tool": b"ok", "sum": b"x"}

    @contextmanager
    def open(self, root):
        self.probes.append(root)
        yield "root"

    @contextmanager
    def child(self, parent, component):
        path = f"{parent}/{component}"
        self.opened.append(path)
        n = self.open_count.get(path, 0) + 1
        self.open_count[path] = n
        if n == 2 and path == self.changed_on_child_reopen:
            self.stamps[path] = replace(self.stamps[path], identity=(1, 99))
        yield path

    def info(self, handle):
        return self.stamps[handle]

    def names(self, handle, limit):
        result = self.index[handle]
        if len(result) > limit:
            raise ValueError("Windows directory entry limit exceeded")
        return set(result)

    def contents(self, handle, limit):
        self.visits.append(handle)
        return self.reads[handle][:limit]

    def check(self):
        backend = {name: getattr(self, name) for name in ("child", "info", "names", "contents")}
        backend["open_prefix"] = self.open
        with patch("runpy.run_path", return_value=backend):
            return self.audit(Path("standalone-core-fixture"), self.expected)

    def test_inventory_permissions_and_unexpected_entries_are_distinct(self):
        verdict = self.check()
        self.assertFalse(verdict["intact"])
        self.assertEqual(verdict["permission_model"], "windows-no-posix-mode")
        self.assertEqual([x["path"] for x in verdict["exact_files"]], ["bin/tool", "sum"])
        self.assertEqual(verdict["preserve"], [{"path": "foreign", "reason": "foreign-path-not-traversed"}])
        self.assertNotIn("root/foreign", self.opened)
        self.assertEqual(len(self.probes), 2)

    def test_reparse_directory_device_and_hardlink_are_not_read(self):
        for reason, stamp in (("foreign-device-not-traversed", Stamp(device=True, size=1, identity=(1, 4))),
                              ("foreign-device-not-traversed", Stamp(size=1, identity=(2, 4))),
                              ("shared-hardlink", Stamp(links=2, size=1, identity=(1, 4)))):
            with self.subTest(reason=reason, stamp=stamp):
                self.stamps["root/bin"] = replace(self.stamps["root/bin"], reparse=True)
                self.stamps["root/sum"] = stamp
                verdict = self.check()
                self.assertEqual(verdict["blocked"], ["bin/tool"])
                self.assertEqual(verdict["preserve"], [
                    {"path": "bin", "reason": "reparse-point-not-followed"},
                    {"path": "foreign", "reason": "foreign-path-not-traversed"},
                    {"path": "sum", "reason": reason},
                ])
                self.assertEqual(self.visits, [])
                self.assertNotIn("root/bin/tool", self.opened)

    def test_reopening_relative_component_must_match_held_identity(self):
        self.changed_on_child_reopen = "root/sum"
        with self.assertRaisesRegex(ValueError, "path changed"):
            self.check()

    def test_bounded_inventory_has_no_file_reads(self):
        self.index["root"] = {f"other-{index}" for index in range(65)}
        with self.assertRaisesRegex(ValueError, "inventory exceeds 64"):
            self.check()
        self.assertFalse(self.visits)
        self.assertFalse(self.opened)


@unittest.skipUnless(os.name == "nt", "requires native Windows handles")
class WindowsAuditHandles(unittest.TestCase):
    def test_exact_native_root_directory_file_and_bounds(self):
        win = runpy.run_path(str(SCRIPTS / "windows-core-audit-handles.py"))
        with tempfile.TemporaryDirectory(prefix="simumonde-handle-audit-") as directory:
            root = Path(directory).resolve() / "native handle audit"
            root.mkdir()
            (root / "expected.txt").write_bytes(b"fixture")
            with win["open_prefix"](root) as held:
                directory_stamp = win["info"](held)
                self.assertTrue(directory_stamp.directory)
                self.assertFalse(directory_stamp.reparse or directory_stamp.device)
                self.assertEqual(win["names"](held, 1), {"expected.txt"})
                with self.assertRaisesRegex(ValueError, "limit exceeded"):
                    win["names"](held, 0)
                with win["child"](held, "expected.txt") as file:
                    stamp = win["info"](file)
                    self.assertFalse(stamp.directory or stamp.reparse or stamp.device)
                    self.assertEqual(stamp.identity[0], directory_stamp.identity[0])
                    self.assertEqual(win["contents"](file, 8), b"fixture")
                    self.assertEqual(win["info"](file), stamp)
                for component in ("..", "dir/item", "file:stream"):
                    with self.subTest(component=component):
                        with self.assertRaises(ValueError):
                            with win["child"](held, component):
                                self.fail("invalid relative component was accepted")


if __name__ == "__main__":
    unittest.main()
