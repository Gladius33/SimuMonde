#!/usr/bin/env python3
"""Render read-only SimuMonde V1 observation frames as an offline SVG."""

import argparse
import math
import os
from pathlib import Path
import struct
import sys
import tempfile


HEADER = struct.Struct("<8sQdI")
ROW = struct.Struct("<IffB")
MAGIC = b"SMRFRM01"
MAX_ROWS_PER_FRAME = 100_000
MAX_STREAM_BYTES = 16 * 1024 * 1024
MAX_FRAMES = 10_000
MAX_AGENTS = 24
MAX_RENDERED_POINTS = 100_000
COLORS = ("#2875ad", "#aa3b24", "#33764d", "#88499b", "#9a650f", "#156e74")


class InvalidStream(ValueError):
    """The input is malformed or exceeds this consumer's bounds."""


def trajectory(stream, selected):
    paths = {}
    consumed = frame_count = points = 0
    first_tick = last_tick = last_time = None
    while True:
        header = stream.read(HEADER.size)
        if not header:
            break
        if len(header) != HEADER.size:
            raise InvalidStream("truncated frame header")
        magic, tick, seconds, count = HEADER.unpack(header)
        if magic != MAGIC:
            raise InvalidStream("unsupported frame version")
        if count > MAX_ROWS_PER_FRAME:
            raise InvalidStream("agent count exceeds V1 limit")
        if not math.isfinite(seconds) or seconds < 0:
            raise InvalidStream("invalid simulation time")
        if last_tick is not None and (tick <= last_tick or seconds < last_time):
            raise InvalidStream("ticks must increase strictly and simulation time must not go backwards")
        if first_tick is None:
            first_tick = tick
        frame_count += 1
        consumed += HEADER.size + count * ROW.size
        if consumed > MAX_STREAM_BYTES or frame_count > MAX_FRAMES:
            raise InvalidStream("stream exceeds this renderer's size or frame limit")
        rows = stream.read(count * ROW.size)
        if len(rows) != count * ROW.size:
            raise InvalidStream("truncated agent rows")
        previous_id = 0
        for agent, x, y, flags in ROW.iter_unpack(rows):
            if (agent <= previous_id or not math.isfinite(x) or not math.isfinite(y)
                    or flags & ~3):
                raise InvalidStream("invalid position, agent ID order or flags")
            previous_id = agent
            if selected and agent not in selected:
                continue
            if agent not in paths:
                if len(paths) >= MAX_AGENTS:
                    raise InvalidStream(f"more than {MAX_AGENTS} agents; select IDs with --agent")
                paths[agent] = []
            points += 1
            if points > MAX_RENDERED_POINTS:
                raise InvalidStream("too many rendered points; select fewer agents or ticks")
            paths[agent].append((frame_count, x, y, flags))
        last_tick, last_time = tick, seconds
    if not paths:
        raise InvalidStream("no selected agent observations")
    if selected - paths.keys():
        raise InvalidStream("one or more selected agent IDs were never observed")
    return paths, first_tick, last_tick, frame_count


def number(value):
    return format(0.0 if value == 0 else value, ".9g")


def make_svg(paths, first_tick, last_tick, frame_count):
    width, height = 960, 600
    xmin = min(row[1] for rows in paths.values() for row in rows)
    xmax = max(row[1] for rows in paths.values() for row in rows)
    ymin = min(row[2] for rows in paths.values() for row in rows)
    ymax = max(row[2] for rows in paths.values() for row in rows)
    scale = min(880 / max(1.0, xmax - xmin), 460 / max(1.0, ymax - ymin))
    xoff = (width - (xmax - xmin) * scale) / 2
    yoff = 70 + (460 - (ymax - ymin) * scale) / 2

    def project(x, y):
        return f"{xoff + (x - xmin) * scale:.3f}", f"{yoff + (y - ymin) * scale:.3f}"

    legend_y = 572
    full_height = height + 24 * ((len(paths) - 1) // 4)
    output = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{full_height}" '
        f'viewBox="0 0 {width} {full_height}" role="img" aria-labelledby="title description">',
        '<title id="title">SimuMonde navigation trajectories</title>',
        f'<desc id="description">{frame_count} frames from tick {first_tick} to {last_tick}; '
        'hollow circle is start, filled circle is end.</desc>',
        '<rect width="100%" height="100%" fill="#f3f6fa"/>',
        '<text x="34" y="34" font-family="sans-serif" font-weight="bold" font-size="21">'
        'SimuMonde navigation</text>',
        f'<text x="34" y="55" font-family="sans-serif" font-size="13">Ticks {first_tick}-{last_tick} '
        f'| {frame_count} frames | hollow: start / filled: end</text>',
    ]
    for index, (agent, rows) in enumerate(sorted(paths.items())):
        color = COLORS[index % len(COLORS)]
        _, sx, sy, _ = rows[0]
        _, ex, ey, flags = rows[-1]
        output.append(
            f'<g id="agent-{agent}" data-start-x="{number(sx)}" data-start-y="{number(sy)}" '
            f'data-end-x="{number(ex)}" data-end-y="{number(ey)}" data-end-flags="{flags}">'
        )
        output.append(f'<title>Agent {agent}: ({number(sx)}, {number(sy)}) to ({number(ex)}, {number(ey)})</title>')
        previous_frame = 0
        commands = []
        for ordinal, x, y, _ in rows:
            px, py = project(x, y)
            # Do not draw a line across frames where this ID was absent.
            command = "L" if commands and ordinal == previous_frame + 1 else "M"
            commands.append(f"{command}{px},{py}")
            previous_frame = ordinal
        output.append(f'<path d="{" ".join(commands)}" fill="none" stroke="{color}" stroke-width="2.4"/>')
        start_x, start_y = project(sx, sy)
        end_x, end_y = project(ex, ey)
        output.extend([
            f'<circle class="start" cx="{start_x}" cy="{start_y}" r="6" fill="none" stroke="{color}" stroke-width="2"/>',
            f'<circle class="end" cx="{end_x}" cy="{end_y}" r="3.5" fill="{color}"/>',
            f'<text x="{34 + index % 4 * 225}" y="{legend_y + index // 4 * 24}" '
            f'fill="{color}" font-family="sans-serif" font-size="13">Agent {agent}</text>',
            '</g>',
        ])
    output.append("</svg>")
    return ("\n".join(output) + "\n").encode("utf-8")


def publish(input_path, output_path, data):
    if output_path == "-":
        sys.stdout.buffer.write(data)
        return
    path = Path(output_path)
    if input_path != "-":
        source = Path(input_path)
        if path.resolve() == source.resolve() or (path.exists() and path.samefile(source)):
            raise InvalidStream("SVG output must not replace the input stream")
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="wb", prefix=".simumonde-svg-",
                                         dir=path.parent, delete=False) as pending:
            temporary = Path(pending.name)
            pending.write(data)
        os.replace(temporary, path)
        temporary = None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", help="binary observation stream, or - for stdin")
    parser.add_argument("output", help="SVG destination, or - for stdout")
    parser.add_argument("--agent", action="append", type=int, default=[], help="render one stable agent ID; repeat up to 24 times")
    args = parser.parse_args()
    selected = set(args.agent)
    if len(args.agent) > MAX_AGENTS or any(not 1 <= agent <= 0xFFFFFFFF for agent in selected):
        parser.error(f"select at most {MAX_AGENTS} positive V1 agent IDs")
    try:
        if args.input == "-":
            data = make_svg(*trajectory(sys.stdin.buffer, selected))
        else:
            with Path(args.input).open("rb") as stream:
                data = make_svg(*trajectory(stream, selected))
        publish(args.input, args.output, data)
    except (OSError, InvalidStream) as error:
        print(f"navigation SVG: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
