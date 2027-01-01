#!/usr/bin/env python3
"""Packs the English word list that the spelling check uses.

Usage: make_words.py ESDB_FOLDER

ESDB_FOLDER is a checkout of https://github.com/en-wl/wordlist at tag rel-2026.02.25, in
which `make` has been run. Writes words.bin next to this script.

Each word is one byte and then its own letters. The byte is the number of letters shared with
the word before, plus 32 when the word is a common one. All of it is packed with zlib.
"""

import subprocess
import sys
import unicodedata
import zlib
from pathlib import Path

REGIONS = ["--regions", "US,GB,CA,AU"]
SPELLINGS = "A,B,Z,C,D"
COMMON = 32
MAX_SHARED = 31


def words(folder: str, size: str, variants: str) -> set[str]:
    """Words up to a size (80 is nearly all, 35 is everyday), without accents or capitals."""
    command = ["./scowl", "word-list", size, SPELLINGS, variants, *REGIONS]
    listed = subprocess.run(command, cwd=folder, check=True, capture_output=True, text=True)
    found = set()
    for word in listed.stdout.split():
        word = unicodedata.normalize("NFD", word.rstrip(".").removesuffix("'s"))
        word = "".join(c for c in word if not unicodedata.combining(c)).lower()
        if word.isascii() and word.isalpha():
            found.add(word)
    return found


def main() -> None:
    folder = sys.argv[1]
    known, common = words(folder, "80", "5"), words(folder, "35", "2")
    packed = bytearray()
    before = ""
    for word in sorted(known | common):
        shared = 0
        limit = min(len(before), len(word), MAX_SHARED)
        while shared < limit and before[shared] == word[shared]:
            shared += 1
        packed.append(shared + (COMMON if word in common else 0))
        packed += word[shared:].encode()
        before = word
    Path(__file__).with_name("words.bin").write_bytes(zlib.compress(bytes(packed), 9))


if __name__ == "__main__":
    main()
