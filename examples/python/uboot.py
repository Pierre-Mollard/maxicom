#!/usr/bin/env python3
"""U-Boot on a running maxicom: stops the autoboot, sets environment variables, saves
them if asked, then boots.

    ./uboot.py bootdelay=5 "bootargs=console=ttyS0,115200 root=/dev/mmcblk0p2"
    ./uboot.py --reset board-reset --save ipaddr=192.168.1.50
    ./uboot.py --no-boot --via "ssh bench maxicom api" serverip=192.168.1.1

Without `--reset`, it waits for the next boot: reset or power the board yourself. Exit codes:
0 done, 1 U-Boot refused a command, 2 wrong options, 3 timed out, 4 no maxicom answered or it
refused (sending needs `device = "on"` in `[api]`, or `ask` and you there).
"""

import argparse
import re
import sys

import maxicom

# what U-Boot prints when a command goes wrong
REFUSED = re.compile(rb"Unknown command|## Error|Usage:")


def command(client, line, prompt, timeout):
    """`line` sent, its answer up to the next prompt; `RuntimeError` when U-Boot refused it"""
    client.send(line.encode() + b"\r")
    found = client.expect(prompt, timeout)
    answer = found.string[: found.start()]
    if REFUSED.search(answer):
        said = answer.decode(errors="replace").strip()
        raise RuntimeError(f"U-Boot refused {line!r}: {said}")
    return answer


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "settings", nargs="*", metavar="NAME=VALUE", help="a variable to set, NAME= to delete it"
    )
    parser.add_argument("--reset", metavar="LINE", help="a command line resetting the board first")
    parser.add_argument(
        "--stop",
        metavar="REGEX",
        default=r"Hit any key to stop autoboot",
        help="a regex: the autoboot countdown",
    )
    parser.add_argument("--key", metavar="TEXT", default=" ", help="what is sent to stop it")
    parser.add_argument(
        "--prompt", metavar="REGEX", default=r"=> ", help="a regex for U-Boot's prompt"
    )
    parser.add_argument("--save", action="store_true", help="saveenv after setting them")
    parser.add_argument("--no-boot", action="store_true", help="stay at U-Boot's prompt")
    parser.add_argument("--boot", metavar="TEXT", default="boot", help="the command booting")
    parser.add_argument(
        "--booted", metavar="REGEX", default=r"Starting kernel", help="a regex: it booted"
    )
    parser.add_argument(
        "--timeout", metavar="SECS", type=float, default=30, help="seconds for each wait"
    )
    maxicom.add_arguments(parser)
    args = parser.parse_args()
    settings = []
    for setting in args.settings:
        name, equal, value = setting.partition("=")
        if not equal or not name:
            parser.error(f"{setting!r} isn't NAME=VALUE")
        settings.append((name, value))

    try:
        with maxicom.from_arguments(args, "uboot") as client:
            client.watch()
            if args.reset:
                client.run(args.reset, timeout=30)
            else:
                print("waiting for U-Boot: reset the board", flush=True)
            client.expect(args.stop, args.timeout if args.reset else None)
            client.send(args.key.encode())
            client.expect(args.prompt, args.timeout)
            for name, value in settings:
                # an empty value deletes the variable
                line = f"setenv {name} {value}".rstrip()
                command(client, line, args.prompt, args.timeout)
                print(f"set {name}", flush=True)
            if args.save:
                command(client, "saveenv", args.prompt, args.timeout)
                print("saved", flush=True)
            if not args.no_boot:
                client.send(args.boot.encode() + b"\r")
                client.expect(args.booted, args.timeout)
                print("booted", flush=True)
    except RuntimeError as refused:
        print(f"ERROR {refused}")
        return 1
    except TimeoutError as late:
        print(f"TIMEOUT {late}")
        return 3
    except maxicom.RpcError as refused:
        print(f"ERROR maxicom refused: {refused}")
        return 4
    except (maxicom.NotFound, OSError) as error:
        print(f"ERROR {error}")
        return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
