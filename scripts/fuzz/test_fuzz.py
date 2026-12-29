#!/usr/bin/env python3
"""Checks that fuzz.py reports each way to fail, with a `hex` that fails so.

  scripts/fuzz/test_fuzz.py
"""
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

import fuzz

FUZZ = pathlib.Path(__file__).resolve().parent / "fuzz.py"
# A `hex build [--release] program.hex` that makes a program out of `cat`.
GOOD = 'printf \'#!/bin/sh\\ncat expected\\n\' > program; chmod +x program'


class Fuzz(unittest.TestCase):
    def fuzz(self, build, *args):
        """Runs fuzz.py with a `hex` that does `build`, on one program."""
        with tempfile.TemporaryDirectory() as folder:
            fake = pathlib.Path(folder, "hex")
            fake.write_text(f"#!/bin/sh\n{build}\n")
            fake.chmod(0o755)
            keep = pathlib.Path(folder, "keep")
            said = subprocess.run(
                [sys.executable, FUZZ, "--hex", fake, "--keep", keep, "--kinds", "loops",
                 "--start", "3", "--count", "1", *args], capture_output=True, text=True)
            kept = sorted(os.listdir(keep / "loops-3")) if keep.exists() else []
            return said.returncode, said.stdout, kept

    def fails(self, build, message, *args):
        code, out, kept = self.fuzz(build, *args)
        self.assertEqual(code, 1, out)
        self.assertIn(message, out)
        self.assertIn("scripts/fuzz/fuzz.py --kinds loops --start 3 --count 1", out)
        self.assertIn("program.hex", kept)
        self.assertIn("expected", kept)

    def test_good(self):
        code, out, kept = self.fuzz(GOOD)
        self.assertEqual((code, kept), (0, []), out)
        self.assertIn("0 of 1 programs failed (1 loops)", out)

    def test_wrong_output(self):
        self.fails(GOOD.replace("cat", "echo wrong; cat"), "line 1 of the output differs")

    def test_wrong_output_of_the_release_build(self):
        wrong = GOOD.replace("cat", "echo wrong; cat")
        self.fails(f'if [ "$2" = --release ]; then {wrong}; else {GOOD}; fi',
                   "hex build --release: line 1 of the output differs")

    def test_crash(self):
        self.fails(GOOD.replace("expected", "expected; kill -SEGV $$"), "exited with -11")

    def test_leak(self):
        self.fails(GOOD.replace("expected", "expected; echo never freed >&2"),
                   "wrote to stderr:\nnever freed")

    def test_build_that_fails(self):
        self.fails("echo no such type >&2; exit 1", "the build failed with 1:\nno such type")

    def test_build_that_never_ends(self):
        self.fails("sleep 60", "the build did not end in 0.5 seconds", "--limit", "0.5")

    def test_nothing_tried(self):
        code, out, _ = self.fuzz(GOOD, "--count", "0")
        self.assertEqual(code, 1, out)

    def test_programs_stay_the_same(self):
        """A seed in a report means the same program later, and anywhere."""
        # `mutants` makes its programs in Rust.
        for kind in fuzz.KINDS.keys() - {"mutants"}:
            self.assertEqual(first_program(kind, 7), first_program(kind, 7), kind)
            self.assertNotEqual(first_program(kind, 7), first_program(kind, 8), kind)


class Stop(Exception):
    pass


class Written(fuzz.Trial):
    """Ends the check of a program when it is to be built."""

    def build(self, source, name="program", release=False):
        raise Stop(source)


def first_program(kind, seed):
    with tempfile.TemporaryDirectory() as folder:
        try:
            fuzz.KINDS[kind](seed, Written(pathlib.Path(folder), None))
        except Stop as stop:
            return str(stop)
    raise AssertionError(f"{kind} {seed} builds nothing")


if __name__ == "__main__":
    unittest.main()
