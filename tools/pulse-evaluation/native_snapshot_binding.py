"""Private in-memory provenance guard for one native developer checkpoint."""
from dataclasses import dataclass, field
import hashlib
import hmac
import re

MAX_BYTES = 8 * 1024 * 1024
MAX_PLAN_BYTES = 4096
SHA = re.compile(r"[a-f0-9]{64}\Z")


def hash_bytes(raw):
    return hashlib.sha256(raw).hexdigest()


def require(ok, text):
    if not ok:
        raise ValueError(text)


@dataclass(frozen=True)
class SnapshotBinding:
    producer_sha256: str
    manifest_sha256: str
    request_sha256: str
    snapshot_sha256: str
    _data: bytes = field(repr=False)

    @classmethod
    def seal(cls, data, producer, manifest, request):
        require(isinstance(data, bytes) and 0 < len(data) <= MAX_BYTES, "invalid snapshot bytes")
        require(isinstance(request, bytes) and 0 < len(request) <= MAX_PLAN_BYTES,
                "invalid resume request")
        require(all(isinstance(x, str) and SHA.fullmatch(x) for x in (producer, manifest)),
                "invalid verified identity")
        return cls(producer, manifest, hash_bytes(request), hash_bytes(data), data)

    def private_bytes(self, destination, manifest, request, *, foreign_audit=False):
        require(all(isinstance(x, str) and SHA.fullmatch(x) for x in (destination, manifest)),
                "invalid verified identity")
        require(isinstance(request, bytes) and 0 < len(request) <= MAX_PLAN_BYTES,
                "invalid resume request")
        require(hmac.compare_digest(self.manifest_sha256, manifest)
                and hmac.compare_digest(self.request_sha256, hash_bytes(request)),
                "asset or request binding differs")
        require(isinstance(self._data, bytes) and 0 < len(self._data) <= MAX_BYTES
                and hmac.compare_digest(self.snapshot_sha256, hash_bytes(self._data)),
                "snapshot binding differs")
        same = hmac.compare_digest(self.producer_sha256, destination)
        require(not same if foreign_audit else same,
                "cross-build restore is not authorized by the exact binding")
        return self._data
