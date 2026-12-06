#!/usr/bin/env python3
"""Check that a macOS binary can start on the oldest macOS it promises.

A Mach-O binary carries the minimum macOS it was linked for (``LC_BUILD_VERSION``'s
``minos``, or the older ``LC_VERSION_MIN_MACOSX``); macOS refuses to start anything whose
minimum is newer than the system. The launcher and the game target macOS 10.15.7 on Intel,
so the Intel release binaries must say 10.15 at most. Their linked frameworks must exist
there too: one built for a later release (ScreenCaptureKit, for instance) would make the
binary fail to load.

This runs ``lipo`` and ``otool`` from the Xcode command line tools, so it only runs on
macOS. The pure functions take their output as text, which ``tests/test_macos_compat.py``
checks on any machine.

    python3 tools/macos_compat.py check target/release/horizon-launcher \\
        --max 10.15.7 --arch x86_64

Exit status 0 means every checked slice is compatible; 1 names what is not.
"""

import argparse
import re
import subprocess
import sys

# Frameworks and library packages introduced after macOS 10.15.7, with the release that
# added them. Linking one makes the whole binary unloadable on Catalina.
TOO_NEW = {
    "ScreenCaptureKit": (12, 3, 0),
    "UniformTypeIdentifiers": (11, 0, 0),
    "WidgetKit": (14, 0, 0),
    "AppIntents": (13, 0, 0),
    "MusicKit": (12, 0, 0),
    "SwiftData": (14, 0, 0),
    "GroupActivities": (12, 0, 0),
    "Charts": (13, 0, 0),
    "TipKit": (14, 0, 0),
}

MACOS_PLATFORM = 1


def version_tuple(text):
    """``10.15.7`` as ``(10, 15, 7)``, so versions compare as numbers."""
    parts = []
    for part in str(text).strip().split("."):
        try:
            parts.append(int(part))
        except ValueError:
            raise SystemExit("not a version: %r" % text)
    while len(parts) < 3:
        parts.append(0)
    return tuple(parts[:3])


def version_text(version):
    major, minor, patch = (tuple(version) + (0, 0, 0))[:3]
    if patch:
        return "%d.%d.%d" % (major, minor, patch)
    return "%d.%d" % (major, minor)


def parse_minos(otool_l):
    """The minimum macOS every slice of ``otool -l`` output declares.

    Returns ``(load command, platform, version)``; platform is None for the older
    ``LC_VERSION_MIN_MACOSX`` command, which has no platform field.
    """
    found = []
    command = None
    platform = None
    for line in otool_l.splitlines():
        text = line.strip()
        if text.startswith("cmd "):
            command = text.split(None, 1)[1]
            platform = None
        elif text.startswith("platform ") and command == "LC_BUILD_VERSION":
            try:
                platform = int(text.split()[1])
            except (IndexError, ValueError):
                platform = None
        elif text.startswith("minos ") and command == "LC_BUILD_VERSION":
            found.append((command, platform, text.split()[1]))
        elif text.startswith("version ") and command == "LC_VERSION_MIN_MACOSX":
            found.append((command, None, text.split()[1]))
    return found


def parse_frameworks(otool_l):
    """The framework names an ``otool -L`` line references."""
    names = set()
    for line in otool_l.splitlines():
        for name in re.findall(r"/([A-Za-z0-9_]+)\.framework/", line):
            names.add(name)
    return names


def inspect(arch, otool_l, otool_libraries, maximum):
    """What stops a slice from running on ``maximum``; empty means it can."""
    problems = []
    declared = parse_minos(otool_l)
    if not declared:
        problems.append(
            "%s: no LC_BUILD_VERSION or LC_VERSION_MIN_MACOSX, so its minimum macOS is unknown"
            % arch
        )
    for command, platform, text in declared:
        if command == "LC_BUILD_VERSION" and platform not in (None, MACOS_PLATFORM):
            problems.append(
                "%s: built for platform %s, not macOS" % (arch, platform)
            )
        try:
            minimum = version_tuple(text)
        except SystemExit:
            problems.append("%s: unreadable minimum macOS %r" % (arch, text))
            continue
        if minimum > maximum:
            problems.append(
                "%s: needs macOS %s, newer than %s"
                % (arch, version_text(minimum), version_text(maximum))
            )
    for name in sorted(parse_frameworks(otool_libraries)):
        introduced = TOO_NEW.get(name)
        if introduced and introduced > maximum:
            problems.append(
                "%s: links %s.framework, which needs macOS %s"
                % (arch, name, version_text(introduced))
            )
    return problems


def tool(command):
    try:
        done = subprocess.run(command, check=True, capture_output=True, text=True)
    except FileNotFoundError:
        raise SystemExit(
            "%s is missing: install the Xcode command line tools (xcode-select --install)"
            % command[0]
        )
    except subprocess.CalledProcessError as error:
        raise SystemExit(
            "%s failed: %s" % (" ".join(command), (error.stderr or "").strip())
        )
    return done.stdout


def arches(path):
    return tool(["lipo", "-archs", path]).split()


def check(path, maximum_text, arch):
    maximum = version_tuple(maximum_text)
    available = arches(path)
    if arch:
        if arch not in available:
            raise SystemExit("%s is %s, not %s" % (path, " ".join(available), arch))
        wanted = [arch]
    else:
        wanted = available
    problems = []
    for name in wanted:
        listing = tool(["otool", "-arch", name, "-l", path])
        libraries = tool(["otool", "-arch", name, "-L", path])
        problems.extend(inspect(name, listing, libraries, maximum))
    if problems:
        print("%s cannot run on macOS %s:" % (path, maximum_text), file=sys.stderr)
        for problem in problems:
            print("  - %s" % problem, file=sys.stderr)
        return 1
    print(
        "%s: %s, macOS %s or later"
        % (path, " ".join(wanted), maximum_text)
    )
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    check_parser = commands.add_parser("check", help="check release binaries")
    check_parser.add_argument("binaries", nargs="+", help="Mach-O files to check")
    check_parser.add_argument(
        "--max",
        required=True,
        help="the oldest macOS that must run them, e.g. 10.15.7",
    )
    check_parser.add_argument(
        "--arch",
        help="only this slice, e.g. x86_64 (universal binaries also carry arm64, "
        "whose minimum is 11.0)",
    )
    args = parser.parse_args(argv)
    failed = False
    for binary in args.binaries:
        failed |= bool(check(binary, args.max, args.arch))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
