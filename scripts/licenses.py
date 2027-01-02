#!/usr/bin/env python3
"""Writes crates/app/licenses.txt: the licenses of all software inside JobHelm.

Most of them ask that their text travels with the program. Every text comes word
for word from the package itself, as Cargo and npm downloaded it, so this needs
both and reaches nothing else. Run it after any change to the dependencies:

    npm --prefix web ci && cargo fetch --locked && scripts/licenses.py

With --check it writes nothing, and fails when the file is not current.
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LIST = ROOT / "crates" / "app" / "licenses.txt"
# Every platform that release.yml builds for.
TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
]
LICENSE_FILE = re.compile(r"(licen[cs]es?|copying|copyright|notice|unlicense)\b.*", re.IGNORECASE)
# Crates without a license file whose authors give the same license in another one.
SAME_LICENSE_AS = {"alloc-stdlib": "alloc-no-stdlib"}
# Program code can have such a name too.
NOT_TEXT = {".rs", ".html", ".toml", ".json", ".py", ".sh"}
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
INTRO = f"""# Software inside JobHelm

JobHelm is made with the packages below. Their licenses follow, as each package
gives them. Where one offers a choice of licenses, JobHelm uses any of them.

The packages of the web page come first, then those of the program. JobHelm
changes none of them, and anyone can get their source code: for the web page at
https://www.npmjs.com/package/NAME, and for the program, including option-ext
under the MPL-2.0, at https://crates.io/crates/NAME/VERSION.

This file is made by scripts/licenses.py. Do not edit it by hand.

SQLite, which is inside libsqlite3-sys, is in the public domain.

## The Rust standard library (MIT OR Apache-2.0)

Copyright (c) The Rust Project Contributors

{MIT}
"""


def cargo(*arguments):
    command = ["cargo", *arguments, "--locked"]
    shown = subprocess.run(command, cwd=ROOT, check=True, capture_output=True)
    return shown.stdout.decode()


def crates():
    """Every crate in the program on any platform, without tests and build tools."""
    inside = set()
    for target in TARGETS:
        tree = ["tree", "-p", "jobhelm", "-e", "normal", "--prefix", "none", "--format", "{p}"]
        for line in cargo(*tree, "--target", target).splitlines():
            name, version = line.split()[:2]
            inside.add((name, version.removeprefix("v")))
    packages = json.loads(cargo("metadata", "--format-version", "1"))["packages"]
    # Without a source, it is a part of JobHelm.
    found = [
        each for each in packages if each["source"] and (each["name"], each["version"]) in inside
    ]
    return sorted(found, key=lambda package: (package["name"], package["version"]))


def texts(package, others):
    """The license files of a crate, or what stands in for them."""
    folder = pathlib.Path(package["manifest_path"]).parent
    files = {
        file
        for file in folder.rglob("*")
        if file.is_file() and LICENSE_FILE.fullmatch(file.name) and file.suffix not in NOT_TEXT
    }
    if package.get("license_file"):
        files.add(folder / package["license_file"])
    if files:
        return [tidy(file.read_text("utf-8", "replace")) for file in sorted(files)]
    sibling = SAME_LICENSE_AS.get(package["name"])
    if sibling in others and others[sibling]["license"] == package["license"]:
        return texts(others[sibling], others)
    terms = package["license"] or ""
    if "MIT" not in re.split(r"[^\w.-]+", terms):
        sys.exit(f"{package['name']} ({terms}) has no license file. Look for its text by hand.")
    who = ", ".join(re.sub(r"\s*<[^>]*>", "", author) for author in package["authors"])
    return [f"Copyright (c) {who or 'the authors of ' + package['name']}\n\n{MIT}"]


def tidy(text):
    lines = text.replace("\r\n", "\n").replace("\f", "\n").split("\n")
    return "\n".join(line.rstrip() for line in lines).strip()


def rust():
    users = {}
    packages = crates()
    others = {package["name"]: package for package in packages}
    for package in packages:
        title = f"{package['name']} {package['version']} ({package['license']})"
        for text in texts(package, others):
            users.setdefault(text, []).append(title)
    parts = sorted(users.items(), key=lambda part: part[1])
    return [f"## {chr(10).join(dict.fromkeys(titles))}\n\n{text}\n" for text, titles in parts]


def web():
    command = ["node", str(ROOT / "web" / "scripts" / "licenses.mjs")]
    shown = subprocess.run(command, cwd=ROOT / "web", check=True, capture_output=True)
    packages = json.loads(shown.stdout)
    return [f"## {each['title']}\n\n{tidy(each['text'])}\n" for each in packages]


def main():
    line = "-" * 78
    made = f"\n{line}\n\n".join([INTRO, *web(), *rust()])
    if sys.argv[1:] == ["--check"]:
        if not LIST.exists() or LIST.read_text("utf-8") != made:
            sys.exit(f"{LIST.relative_to(ROOT)} is not current. Run scripts/licenses.py.")
    else:
        LIST.write_text(made, "utf-8", newline="\n")


if __name__ == "__main__":
    main()
