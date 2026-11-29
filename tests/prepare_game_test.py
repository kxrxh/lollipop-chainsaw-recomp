"""Check import validation and preservation of existing game data."""

import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts import game


class GameImportTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="lollipop-import-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "owner's $game [1] Ж"
        self.source.mkdir()
        self.destination = self.root / "custom game [2]"

    def fixture(self):
        data = b"synthetic test executable"
        (self.source / "default.xex").write_bytes(data)
        for name in ("AshGame", "Engine"):
            (self.source / name).mkdir()
        override = patch.object(game, "GAME_HASH", hashlib.sha256(data).hexdigest())
        override.start()
        self.addCleanup(override.stop)

    def test_invalid_inputs(self):
        with self.assertRaisesRegex(RuntimeError, "Missing default.xex"):
            game.import_game(self.source, self.destination)
        (self.source / "default.xex").write_bytes(b"wrong version")
        with self.assertRaisesRegex(RuntimeError, "Unsupported default.xex"):
            game.import_game(self.source, self.destination)
        archive = self.root / "disc.zip"
        archive.touch()
        with self.assertRaisesRegex(RuntimeError, "Input must be"):
            game.import_game(archive, self.destination)

    def test_existing_destination_is_never_overwritten(self):
        iso = self.root / "disc.iso"
        iso.touch()
        for name in ("game", "custom game"):
            target = self.root / name
            target.mkdir()
            canary = target / "preserve.txt"
            canary.write_bytes(b"preserve")
            with self.assertRaisesRegex(RuntimeError, "will not be overwritten"):
                game.import_game(iso, target)
            self.assertEqual(canary.read_bytes(), b"preserve")

    def test_valid_copy_same_path_and_nested_destination(self):
        self.fixture()
        self.assertEqual(game.import_game(self.source, self.source), self.source.resolve())
        with self.assertRaisesRegex(RuntimeError, "inside the input"):
            game.import_game(self.source, self.source / "nested")
        game.import_game(self.source, self.destination)
        self.assertEqual((self.destination / "default.xex").read_bytes(), (self.source / "default.xex").read_bytes())
        self.assertTrue((self.destination / "Engine").is_dir())

    def test_failed_extraction_keeps_the_input_and_partial_directory(self):
        iso = self.root / "disc.iso"
        iso.write_bytes(b"original ISO")

        def fail(arguments):
            stage = Path(arguments[arguments.index("-d") + 1])
            stage.mkdir()
            (stage / "partial").touch()
            raise subprocess.CalledProcessError(1, arguments)

        with patch.object(game.shutil, "which", return_value="extract-xiso"), patch.object(game, "run", side_effect=fail):
            with self.assertRaisesRegex(RuntimeError, "partial files remain"):
                game.import_game(iso, self.destination)
        self.assertEqual(iso.read_bytes(), b"original ISO")
        self.assertFalse(self.destination.exists())
        self.assertEqual(len(list(self.root.glob("import-*/partial"))), 1)
