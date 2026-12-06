"""Verify one isolated native timing footer against the unchanged simulation output."""
import re

POS = re.compile(rb"0|[1-9][0-9]{0,14}\Z")
LIMIT = 32768
MAX_NS = 600 * 10**9


def need(ok, message):
    if not ok:
        raise ValueError(message)


def measure(raw, reference, elapsed_ms, external_ns):
    need(type(elapsed_ms) is int and 0 < elapsed_ms <= 120000 and elapsed_ms % 20 == 0,
         "invalid simulated horizon")
    need(type(external_ns) is int and 0 < external_ns <= MAX_NS, "unexpected host measurement")
    need(0 < len(raw) <= LIMIT and raw.isascii() and raw.endswith(b"\n"), "invalid native timing reply")
    body, footer = raw[:-1].rsplit(b"\n",1)
    body += b"\n"
    need(body == reference and body.startswith(b"simumonde-native-cardio-renal-preset-v1\t")
         and body.endswith(f"complete\t{elapsed_ms}\tsample-before-exercise-command\n".encode()),
         "timed trajectory changed or did not complete")
    tag = footer.split(b"\t")
    need(len(tag) == 7 and tag[:2] == [b"native-timing", b"steady-clock-ns"]
         and all(POS.fullmatch(x) for x in tag[2:]), "invalid timing footer")
    init,advance,total,sim,steps = map(int,tag[2:])
    need(0 < init and 0 < advance and init + advance <= total <= external_ns,
         "timing components do not fit measured wall time")
    need(sim == elapsed_ms and steps == sim // 20, "timing is not bound to native steps")
    return {"initialization_ns":init,"advance_ns":advance,
            "other_native_ns":total-init-advance,"native_total_ns":total,"external_wall_ns":external_ns,
            "sampled_simulated_ms":sim,"native_steps":steps}
