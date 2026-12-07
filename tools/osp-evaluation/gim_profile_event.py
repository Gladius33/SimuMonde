"""Cross only two source-authored virtual profiles with one stock model event."""
from hashlib import sha256
import re
import xml.etree.ElementTree as ET

from gim_author_table import OVERLAY_PINS, overlay
from gim_sealed_reference import PROTOCOL, require, unique

ACTIVE_ID = "28245"
ACTIVE_TAG = re.compile(rb'<P(?=[^>]*\bid="28245")[^>]*>')
ARMS = ("control", "event")


def digest(raw):
    return sha256(raw).hexdigest()


def inspect(raw, profile, arm):
    require(profile in OVERLAY_PINS and arm in ARMS and type(raw) is bytes)
    require(b"<!DOCTYPE" not in raw and b"<!ENTITY" not in raw)
    params = unique(ET.fromstring(raw).findall("{*}ParameterList/{*}P"))
    flags = {i: p for i, p in params.items() if p.get("path", "").endswith("|ProtocolSchemaItem|Active")}
    require(len(flags) == 17 and flags[ACTIVE_ID].get("path") == PROTOCOL + "Active")
    require(all(p.get("formulaId") is None
                and p.get("value") == ("1" if arm == "event" and i == ACTIVE_ID else "0")
                for i, p in flags.items()))
    start = params["28244"]
    require(start.get("path") == PROTOCOL + "Start time" and start.get("value") == "0"
            and start.get("unit") == "min" and start.get("formulaId") is None)


def patch(raw, enabled):
    require(type(enabled) is bool)
    matches = list(ACTIVE_TAG.finditer(raw))
    require(len(matches) == 1)
    tag = matches[0]
    old = b'value="0"' if enabled else b'value="1"'
    new = b'value="1"' if enabled else b'value="0"'
    patched, count = re.subn(rb'\b' + old, new, tag[0])
    require(count == 1)
    return raw[:tag.start()] + patched + raw[tag.end():]


def verify_arm(raw, profile, arm):
    inspect(raw, profile, arm)
    normalized = patch(raw, False) if arm == "event" else raw
    require(digest(normalized) == OVERLAY_PINS[profile])


def derive(stock, parameter_table, profile):
    control, provenance = overlay(stock, parameter_table, profile)
    event = patch(control, True)
    verify_arm(control, profile, "control")
    verify_arm(event, profile, "event")
    return {"control": control, "event": event}, provenance
