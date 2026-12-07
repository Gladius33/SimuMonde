"""Strict fictional adult physiology receipts, separate from model execution."""
from dataclasses import dataclass
import json
import math
import re

SCHEMA = "simumonde-osp-fictional-adult-profile-v1"
DATABASE_PIN = "aec61433ddddf39ec5c832bda90a6977a25ea5427e77edc08f2d97a751fe1469"
PHYSIOLOGY = "PK-Sim-12.3.173"
DISTRIBUTED_TOPOLOGY = "a88c28cda789bba902c98df5316f20cfe98af5b3272c22fae4e74390d8618df8"
DERIVED_TOPOLOGY = "355bee44cdc52183751e5a862f969fdfe435bc86a7068f6d39dd499d69a09b9a"
FIELDS = (
    ("age", "year(s)", "distributed"),
    ("height", "dm", "distributed"),
    ("weight", "kg", "derived"),
    ("liver_volume", "l", "distributed"),
)
MAX_INPUT = 256
MAX_OUTPUT = 8192


@dataclass(frozen=True)
class Profile:
    sex_model: str
    age: int
    height_cm: int
    weight_kg: int
    seed: int


def require(condition):
    if not condition:
        raise ValueError("unverified fictional adult physiology")


def plan(raw):
    require(0 < len(raw) <= MAX_INPUT and raw.endswith(b"\n") and b"\r" not in raw)
    title, *rows = raw[:-1].decode("ascii").split("\n")
    require(title == SCHEMA and len(rows) == 5)
    sex = {"sex-model\tmale": "male", "sex-model\tfemale": "female"}.get(rows[0])
    require(sex is not None)
    matched = []
    for row, name, minimum, maximum in zip(rows[1:], ("age-years", "height-cm", "weight-kg", "seed"),
                                            (18, 145, 45, 1), (65, 205, 125, 999999999),
                                            strict=True):
        tag, sep, word = row.partition("\t")
        require(tag == name and sep and re.fullmatch(r"[1-9][0-9]{0,8}", word))
        value = int(word)
        require(minimum <= value <= maximum)
        matched.append(value)
    return Profile(sex, *matched)


def unique(pairs):
    result = dict(pairs)
    require(len(pairs) == len(result))
    return result


def verify(request, native):
    require(0 < len(native) <= MAX_OUTPUT and native.endswith(b"\n") and native.count(b"\n") == 1)
    body = json.loads(native.decode("ascii"), object_pairs_hook=unique)
    require(isinstance(body, dict))
    expected = {"schema": SCHEMA, "database_sha256": DATABASE_PIN, "vendor": PHYSIOLOGY,
                "distributed_count": 96, "derived_count": 53, "seed": request.seed,
                "distributed_topology": DISTRIBUTED_TOPOLOGY, "derived_topology": DERIVED_TOPOLOGY,
                "models_run": 0, "treatment": False, "disease": False}
    require(set(body) == set(expected) | {"distributed_values", "derived_values"} |
            {key for key, _, _ in FIELDS})
    require(all(type(body[k]) is type(v) and body[k] == v for k, v in expected.items()))
    for key in ("distributed_values", "derived_values"):
        require(isinstance(body[key], str) and re.fullmatch(r"[0-9a-f]{64}", body[key]))
    require(body["distributed_values"] != body["derived_values"])
    for key, unit, category in FIELDS:
        obs = body[key]
        require(isinstance(obs, dict) and set(obs) == {"value", "unit", "category"})
        require(obs["unit"] == unit and obs["category"] == category)
        require(type(obs["value"]) in (int, float) and math.isfinite(obs["value"]) and obs["value"] > 0)
    require(body["age"]["value"] == request.age)
    require(abs(body["height"]["value"] - request.height_cm / 10) < 1e-10)
    # Weight is a sum of derived organ masses, not a directly applied field.
    require(abs(body["weight"]["value"] - request.weight_kg) < 0.0003)
    require(body["liver_volume"]["value"] < 10)
    return body


def wire(result):
    rows = [
        "simumonde-osp-fictional-adult-profile-native-v1",
        f"identity\t{result['vendor']}\t{result['database_sha256']}",
        f"seed\t{result['seed']}",
        f"groups\t{result['distributed_count']}\t{result['derived_count']}",
        f"distributed\t{result['distributed_topology']}\t{result['distributed_values']}",
        f"derived\t{result['derived_topology']}\t{result['derived_values']}",
    ]
    for key, family, origin in FIELDS:
        rows.append(f"measure\t{key}\t{result[key]['value']}\t{family}\t{origin}")
    rows.append("complete\ttwo-exact-fresh-generations\tno-model-no-disease-no-treatment")
    return "\n".join(rows) + "\n"
