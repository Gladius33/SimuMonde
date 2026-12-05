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


def summarize_interchange(cases):
    """Treat foreign completion as diagnostic evidence, never verified portability."""
    groups = {(0, 1): {}, (1, 0): {}}
    profiles = set()
    for case in cases:
        profile = case["profile"]
        require(profile not in profiles, "duplicate native fixture")
        profiles.add(profile)
        seen = set()
        for row in case["interchange"]:
            direction = row["source"], row["destination"]
            key = direction, row["cut_ms"]
            require(direction in groups and key not in seen and row["foreign_exact_path_refused"] is True,
                    "invalid interchange direction, duplicate cut, or missing refusal")
            seen.add(key)
            status = row["foreign_diagnostic"]
            label = ("worker-refused-or-incomplete" if status["completed"] is False else
                     "sampled-values-match-not-portability"
                     if status["all_values_bit_identical"] else "observed-foreign-differences")
            bucket = groups[direction]
            bucket[label] = bucket.get(label, 0) + 1
        require(all(sum(key[0] == direction for key in seen) == 3 for direction in groups),
                "each fixture must test all three cuts in both directions")
    require(len(profiles) == 2, "wrong fixture coverage")
    return [{"source": src, "destination": dest, "exact_build_binding_required": True,
             "cross_build_equivalence_claimed": False, "diagnostic_counts": stats}
            for (src, dest), stats in groups.items()]
