"""Run the portable Python tooling regression tests."""

import unittest
from .build_tools import ROOT


def add_arguments(parser):
    parser.add_argument("--pattern", default="*_test.py")


def main(args):
    suite = unittest.defaultTestLoader.discover(str(ROOT / "tests"), pattern=args.pattern)
    if not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful():
        raise RuntimeError("Python tooling tests failed.")
