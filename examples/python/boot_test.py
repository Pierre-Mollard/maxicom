#!/usr/bin/env python3
"""A boot test for CI, on a running maxicom: resets the board, waits for its prompt,
sends a test command and reads PASS or FAIL in its answer. One result line on stdout.

    ./boot_test.py selftest
    ./boot_test.py --reset "dtr off; rts on; sleep 100; rts off" --prompt "=> $" "run tests"
    ./boot_test.py --via "ssh bench maxicom api" selftest

The reset is a maxicom command line, `board-reset` by default (a profile's command). Exit codes:
0 passed, 1 failed, 2 wrong options, 3 timed out, 4 no maxicom answered or it refused (the
reset and the send need `device = "on"` in `[api]`, or `ask` and you there).
"""

import argparse
import sys
import time

import maxicom

NEWLINES = {"cr": b"\r", "lf": b"\n", "crlf": b"\r\n"}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("test", help="the command the board runs its tests with")
    parser.add_argument(
        "--reset", metavar="LINE", default="board-reset", help="the command line resetting it"
    )
    parser.add_argument(
        "--prompt", metavar="REGEX", default=r"[>#$] $", help="a regex for the board's prompt"
    )
    parser.add_argument(
        "--pass", metavar="REGEX", dest="passed", default="PASS", help="a regex: the tests passed"
    )
    parser.add_argument(
        "--fail", metavar="REGEX", dest="failed", default="FAIL", help="a regex: they failed"
    )
    parser.add_argument("--newline", choices=NEWLINES, default="cr", help="what ends the command")
    parser.add_argument(
        "--boot-timeout", metavar="SECS", type=float, default=30, help="seconds to the prompt"
    )
    parser.add_argument(
        "--timeout", metavar="SECS", type=float, default=60, help="seconds to the result"
    )
    maxicom.add_arguments(parser)
    args = parser.parse_args()

    started = time.monotonic()
    try:
        with maxicom.from_arguments(args, "boot-test") as client:
            # from here on, so the boot log isn't missed
            client.watch()
            client.run(args.reset, timeout=30)
            client.expect(args.prompt, args.boot_timeout)
            client.send(args.test.encode() + NEWLINES[args.newline])
            result = f"(?P<passed>{args.passed})|(?P<failed>{args.failed})"
            found = client.expect(result, args.timeout)
    except TimeoutError as late:
        print(f"TIMEOUT {late}")
        return 3
    except maxicom.RpcError as refused:
        print(f"ERROR maxicom refused: {refused}")
        return 4
    except (maxicom.NotFound, OSError) as error:
        print(f"ERROR {error}")
        return 4
    took = time.monotonic() - started
    said = found.group().decode(errors="replace")
    if found.group("passed") is not None:
        print(f"PASS {args.test!r} in {took:.1f} s: {said}")
        return 0
    print(f"FAIL {args.test!r} in {took:.1f} s: {said}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
