#!/usr/bin/env python3
"""A log watcher on a running maxicom: follows the lines received, counts them by
level and tag, and shows you a notification in maxicom when one looks like a crash. Ctrl-C, or
maxicom quitting, prints the counts.

    ./log_watch.py
    ./log_watch.py --levels E --crash "watchdog|reboot"
    ./log_watch.py --line "^\\[(?P<level>\\w+)\\] (?P<tag>\\w+):" --levels ERROR,WARN

A line is counted when `--line` matches it with its `level` and `tag` groups; the default reads
`W (1234) wifi: text`, a level letter, a time and a tag. Only the `--levels` given are counted.
Exit codes: 0 done, 2 wrong options, 4 no maxicom answered or it refused.
"""

import argparse
import re
import sys
import time
from collections import Counter

import maxicom

LINE = r"^(?P<level>[EWIDV]) \([\d:.]+\) (?P<tag>[^:]+):"
CRASH = r"(?i)panic|backtrace|fatal|hard ?fault|assert(ion)? failed"
# a crash prints many lines: one notification for them
QUIET_SECS = 5
# the colors a log can come in, taken off before matching
COLORS = re.compile(r"\x1b\[[0-9;]*m")


def watch(client, lines, line_regex, levels, crash_regex, counts):
    """Counts in `counts` until the loop ends, the crashes under the key `crashes`"""
    notified = None
    for line in lines:
        line = COLORS.sub("", line)
        found = line_regex.search(line)
        if found and found.group("level") in levels:
            counts[found.group("level"), found.group("tag").strip()] += 1
        if crash_regex.search(line):
            counts["crashes"] += 1
            print(f"crash: {line}", flush=True)
            now = time.monotonic()
            if notified is None or now - notified > QUIET_SECS:
                notified = now
                client.notify("error", f"crash: {line[:60]}")


def report(counts):
    crashes = counts.pop("crashes", 0)
    if counts:
        width = max(len(tag) for _, tag in counts)
        print(f"{'level':<6}{'tag':<{width + 2}}count")
        for (level, tag), count in counts.most_common():
            print(f"{level:<6}{tag:<{width + 2}}{count}")
    print(f"crashes: {crashes}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--line", metavar="REGEX", default=LINE, help="a regex with the groups level and tag"
    )
    parser.add_argument(
        "--levels", metavar="LIST", default="E,W", help="the levels counted, comma-separated"
    )
    parser.add_argument(
        "--crash", metavar="REGEX", default=CRASH, help="a regex for a line that is a crash"
    )
    maxicom.add_arguments(parser)
    args = parser.parse_args()
    line_regex, crash_regex = re.compile(args.line), re.compile(args.crash)
    if not {"level", "tag"} <= set(line_regex.groupindex):
        parser.error("--line needs the groups (?P<level>...) and (?P<tag>...)")
    levels = set(args.levels.split(","))

    try:
        client = maxicom.from_arguments(args, "log-watch")
    except (maxicom.NotFound, OSError) as error:
        print(f"ERROR {error}", file=sys.stderr)
        return 4
    counts = Counter()
    with client:
        try:
            lines = client.lines()
            print("watching, Ctrl-C to stop", flush=True)
            watch(client, lines, line_regex, levels, crash_regex, counts)
        except KeyboardInterrupt:
            pass
        except maxicom.RpcError as refused:
            print(f"ERROR maxicom refused: {refused}", file=sys.stderr)
            return 4
        finally:
            report(counts)
    return 0


if __name__ == "__main__":
    sys.exit(main())
