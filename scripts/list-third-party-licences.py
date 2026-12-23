"""Writes the "Rust crates" part of THIRD-PARTY-NOTICES.md. Run it through
list-third-party-licences.sh, which says what it needs.

The crates listed are the normal dependencies (not build-script or test dependencies) of the
programs below, procedural macros included, for every target platform, with the features their
builds turn on. Each crate's licence is
the one its Cargo.toml declares. Its copyright lines are taken from the licence files it ships, or,
when those carry none, its authors from Cargo.toml, or else its repository. Licence texts are SPDX's standard texts.
"""

import json
import os
import re
import subprocess
import sys
import urllib.request

# The programs the repository builds, and the features their builds use: the desktop, Android
# and libretro game, the web game (`netplay`), the game for H133 devices, the packer, the online
# service and the test bot.
PROGRAMS = ["retro-mugen", "retro-mugen-h133", "retro-mugen-packer", "lobby-service", "retro-mugen-bot"]
FEATURES = ["retro-mugen/native", "retro-mugen/libretro", "retro-mugen/netplay"]

# SPDX's licence list, pinned so that a refresh changes only what the crates changed.
SPDX_TEXTS = "https://raw.githubusercontent.com/spdx/license-list-data/v3.29.0/text/{}.txt"

NOTICES = "THIRD-PARTY-NOTICES.md"
BEGIN = "<!-- BEGIN rust-crates: written by scripts/list-third-party-licences.sh; do not edit -->"
END = "<!-- END rust-crates -->"

LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright)", re.IGNORECASE)
COPYRIGHT_LINE = re.compile(r"^\s*(copyright\s*(\(c\)|©|\d)|©)", re.IGNORECASE)
# Lines of a licence's own template, not a holder: "Copyright [yyyy] [name of copyright owner]".
TEMPLATE_LINE = re.compile(r"[\[<{]\s*(yyyy|year|name|copyright)", re.IGNORECASE)
LONGEST_COPYRIGHT_LINE = 200


def cargo(root, *arguments):
    return subprocess.run(["cargo", *arguments], cwd=root, check=True, capture_output=True, text=True).stdout


def used_crates(root):
    """(name, version) of every crate from a registry the programs use."""
    selection = [argument for program in PROGRAMS for argument in ("-p", program)]
    tree = cargo(
        root, "tree", "--locked", "--edges", "normal", "--target", "all", "--prefix", "none",
        "--format", "{p}", "--features", ",".join(FEATURES), *selection,
    )
    crates = set()
    for line in tree.splitlines():
        parts = line.replace("(*)", "").replace("(proc-macro)", "").split()
        # A workspace crate prints its path after the version: "mugen-text v0.1.0 (/…)".
        if len(parts) == 2 and parts[1].startswith("v"):
            crates.add((parts[0], parts[1][1:]))
    return crates


def normalised_expression(expression):
    """One spelling per licence choice: "MIT/Apache-2.0" and "Apache-2.0 OR MIT" alike."""
    expression = " ".join(expression.replace("/", " OR ").split())
    if "(" in expression or " AND " in expression:
        return expression
    return " OR ".join(sorted(set(expression.split(" OR ")), key=str.lower))


def licence_identifiers(expression):
    words = re.findall(r"[A-Za-z0-9.+-]+", expression)
    return {word for word in words if word not in ("OR", "AND", "WITH")}


def copyright_lines(package):
    directory = os.path.dirname(package["manifest_path"])
    lines = []
    for name in sorted(os.listdir(directory)):
        path = os.path.join(directory, name)
        if not (LICENCE_FILE.match(name) and os.path.isfile(path)):
            continue
        with open(path, encoding="utf-8", errors="replace") as file:
            for line in file:
                line = " ".join(line.split())
                if (
                    COPYRIGHT_LINE.match(line)
                    and not TEMPLATE_LINE.search(line)
                    and len(line) <= LONGEST_COPYRIGHT_LINE
                    and line not in lines
                ):
                    lines.append(line)
    if lines:
        return lines
    authors = [re.sub(r"\s*<[^>]*>", "", author) for author in package.get("authors", [])]
    if authors:
        return ["Authors: " + ", ".join(authors)]
    # A crate that names nobody: its holders are in its source.
    return [f"See {package['repository']}"] if package.get("repository") else []


def licence_text(identifier):
    with urllib.request.urlopen(SPDX_TEXTS.format(identifier), timeout=60) as response:
        return response.read().decode("utf-8").strip()


def escaped(text):
    return text.replace("|", "\\|")


def section(crates_by_expression, identifiers):
    count = sum(len(crates) for crates in crates_by_expression.values())
    lines = [
        BEGIN,
        "",
        f"{count} crates from crates.io, grouped by the licence each declares. Where a crate offers a",
        "choice (`OR`), any one of the licences it names applies. Each licence's text follows once.",
        "",
    ]
    for expression in sorted(crates_by_expression, key=str.lower):
        lines += [f"### {expression}", "", "| Crate | Version | Copyright |", "|---|---|---|"]
        for (name, version), holders in sorted(crates_by_expression[expression].items()):
            lines.append(f"| {name} | {version} | {escaped('<br>'.join(holders)) or '—'} |")
        lines.append("")
    lines += ["### Licence texts", ""]
    for identifier in sorted(identifiers, key=str.lower):
        lines += [f"#### {identifier}", "", "```", licence_text(identifier), "```", ""]
    lines.append(END)
    return "\n".join(lines)


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else os.getcwd()
    used = used_crates(root)
    # Every feature, so that the table holds every crate the tree can name.
    metadata = json.loads(cargo(root, "metadata", "--locked", "--all-features", "--format-version", "1"))
    crates_by_expression = {}
    identifiers = set()
    found = set()
    for package in metadata["packages"]:
        key = (package["name"], package["version"])
        if package.get("source") is None or key not in used:
            continue
        if package.get("license"):
            expression = normalised_expression(package["license"])
            identifiers |= licence_identifiers(expression)
        else:
            expression = "Licence file only (see the crate's source)"
        crates_by_expression.setdefault(expression, {})[key] = copyright_lines(package)
        found.add(key)
    if found != used:
        sys.exit(f"list-third-party-licences: no metadata for {sorted(used - found)}")

    path = os.path.join(root, NOTICES)
    with open(path, encoding="utf-8") as file:
        notices = file.read()
    start, end = notices.find(BEGIN), notices.find(END)
    if start < 0 or end < start:
        sys.exit(f"list-third-party-licences: {NOTICES} has no {BEGIN!r} … {END!r} block")
    notices = notices[:start] + section(crates_by_expression, identifiers) + notices[end + len(END):]
    with open(path, "w", encoding="utf-8") as file:
        file.write(notices)
    print(f"list-third-party-licences: {len(used)} crates written to {NOTICES}")


if __name__ == "__main__":
    main()
