"""Archived sparse-render oracle and reconstruction through the native binary."""

from contextlib import contextmanager
from http.client import HTTPConnection
import importlib.util
import json
import os
from pathlib import Path
import queue
import struct
import subprocess
import tempfile
import threading
import unittest

ROOT = Path(__file__).resolve().parents[2]


@unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
class ArchivedSparseRender(unittest.TestCase):
    def test_pinned_stream_applies_same_tick_sparse_change_and_old_base_resync(self):
        spec = importlib.util.spec_from_file_location(
            "archive_reference", ROOT / "scripts" / "verify-reference-browser.py"
        )
        archive = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(archive)
        script = """
import assert from 'node:assert/strict';
import { World } from './src/core.mjs';
import { renderFrame } from './src/render-adapter.mjs';
import { createRenderStream, applyRenderPacket } from './src/render-stream.mjs';
const world = new World(16, 7341);
for (let slot = 0; slot < world.capacity; slot++) {
  world.x[slot]=1000+slot;
  world.y[slot]=700;
}
world.x[0]=100;
world.x[1]=1901;
world.setPlayer(1000,700);
const stream=createRenderStream();
const first=stream.read(renderFrame(world,'first',16),0).full;
world.setPlayer(1032,700);
world.x[2]+=1;
const before=JSON.stringify(world.serialize());
const changed=renderFrame(world,'first',16);
const delta=stream.read(changed,first.revision);
assert.equal(delta.baseTick,delta.tick);
assert.deepEqual(delta.remove,[1]);
assert.deepEqual(delta.upsert.map(row=>row.id),[2,3]);
assert.deepEqual(applyRenderPacket(first,delta).entities,changed.entities);
assert.equal(JSON.stringify(world.serialize()),before);
for(let index=0;index<8;index++) stream.read(changed,0);
assert(stream.read(changed,first.revision).full);
assert(stream.read(renderFrame(world,'reset',16),delta.revision).full);
process.stdout.write('ok');
"""
        with tempfile.TemporaryDirectory() as directory:
            reference = archive.extract_reference(
                Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), Path(directory)
            )
            result = subprocess.run(
                ["node", "--input-type=module", "-e", script],
                cwd=reference, capture_output=True, timeout=15, check=False,
                env={key: value for key, value in os.environ.items()
                     if not key.upper().startswith("NODE_")},
            )
        self.assertEqual(result.returncode, 0, "private archived sparse render check failed")
        self.assertEqual(result.stdout, b"ok")


@contextmanager
def serve(executable, checkpoint):
    with subprocess.Popen(
        [executable, str(checkpoint), "0", "--population", "1000", "--operator-console"],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    ) as process:
        ready = queue.Queue(maxsize=1)
        reader = threading.Thread(target=lambda: ready.put(process.stdout.readline()), daemon=True)
        reader.start()
        try:
            address = ready.get(timeout=8).strip()
            host, port = address.split(":")
            if host != "127.0.0.1" or not port.isdecimal():
                raise ValueError("unexpected loopback listener")
            yield f"http://{address}"
        finally:
            process.kill()
            process.wait(timeout=5)
            reader.join(timeout=5)


def request(base, path, body=None, media=None):
    if not base.startswith("http://127.0.0.1:"):
        raise ValueError("the renderer acceptance must stay on loopback")
    connection = HTTPConnection("127.0.0.1", int(base.rsplit(":", 1)[1]), timeout=3)
    try:
        headers = {} if body is None else {
            "Content-Type": "application/vnd.simumonde." + media,
            "Origin": base,
        }
        connection.request("GET" if body is None else "POST", path,
                           body=None if body is None else body.encode("ascii"), headers=headers)
        response = connection.getresponse()
        if response.status != 200:
            raise ValueError(f"unexpected native renderer status: {response.status}")
        data = response.read(150_001)
        if len(data) > 150_000:
            raise ValueError("oversized native renderer response")
        return data
    finally:
        connection.close()


def decode_frame(data):
    magic, tick, time, count = struct.unpack_from("<8sQdI", data)
    if magic != b"SMRFRM01" or 28 + count * 13 != len(data):
        raise ValueError("bad native frame")
    agents = [
        {"id": agent, "x": x, "y": y, "moving": bool(flags & 1), "at_goal": bool(flags & 2)}
        for agent, x, y, flags in struct.iter_unpack("<IffB", data[28:])
    ]
    return tick, time, agents


def reconstruct(older, delta):
    if (older["epoch"], older["revision"], older["limit"]) != (
        delta["epoch"], delta["base_revision"], delta["limit"],
    ):
        raise ValueError("wrong stream baseline")
    visible = {agent["id"]: agent for agent in older["agents"]}
    for agent in delta["remove"]:
        del visible[agent]
    for agent in delta["upsert"]:
        visible[agent["id"]] = agent
    return sorted(visible.values(), key=lambda row: row["id"])


@unittest.skipUnless(all(os.environ.get(key) for key in (
    "SIMUMONDE_NAVIGATION_HTTP_BIN", "SIMUMONDE_MOBILITY_BIN",
)), "native binaries not supplied")
class NativeSparseRender(unittest.TestCase):
    def test_reconstruct_real_native_observer_movements_and_resync(self):
        cli = os.environ["SIMUMONDE_MOBILITY_BIN"]
        http = os.environ["SIMUMONDE_NAVIGATION_HTTP_BIN"]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "native"
            subprocess.run([cli, "session-init", str(path), "--population", "1000"],
                           check=True, capture_output=True, timeout=15)
            with serve(http, path) as base:
                def stream(previous=None, limit=500):
                    route = f"/visible-stream/{limit}"
                    if previous:
                        route += f"/{previous['epoch']}/{previous['revision']}"
                    return json.loads(request(base, route))

                def verifies(packet, agents):
                    tick, time, binary = decode_frame(request(base, "/visible-frame/500"))
                    self.assertEqual((packet["tick"], packet["time_seconds"]), (tick, time))
                    self.assertEqual([{**row, **{axis: struct.unpack("<f", struct.pack("<f", row[axis]))[0]
                                                for axis in ("x", "y")}} for row in agents], binary)

                initial = stream()
                verifies(initial, initial["agents"])
                for direction in ("east", "south"):
                    for step in range(12):
                        request(base, "/observer", f"renderer-stream-view-{direction}-{step} {direction}",
                                "observer-command")
                moved_bytes = path.read_bytes()
                delta = stream(initial)
                self.assertEqual(delta["tick"], initial["tick"])
                self.assertTrue(delta["remove"])
                self.assertTrue(delta["upsert"])
                verifies(delta, reconstruct(initial, delta))
                current = stream()
                self.assertEqual(path.read_bytes(), moved_bytes)
                for step in range(3):
                    request(base, "/advance", f"renderer-stream-step-{step} 650", "navigation-command")
                stepped_bytes = path.read_bytes()
                advanced = stream(current)
                self.assertGreater(advanced["tick"], current["tick"])
                self.assertTrue(any(row["id"] == 1 for row in advanced["upsert"]))
                verifies(advanced, reconstruct(current, advanced))
                self.assertIn("agents", stream(current, limit=2))
                for _ in range(8):
                    stream()
                self.assertIn("agents", stream(initial))
                self.assertEqual(path.read_bytes(), stepped_bytes)
            with serve(http, path) as base:
                restarted = stream(advanced)
                self.assertIn("agents", restarted)
                self.assertNotEqual(restarted["epoch"], advanced["epoch"])
                verifies(restarted, restarted["agents"])
                self.assertEqual(path.read_bytes(), stepped_bytes)
