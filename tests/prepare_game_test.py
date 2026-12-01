"""Check import validation and preservation of existing game data."""

import hashlib
import re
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

    def test_verified_discs_select_their_own_manifest(self):
        self.fixture()
        for digest, template in ((game.GAME_HASH, "lollipop_manifest.toml"),
                                 (game.JAPAN_GAME_HASH, "lollipop_japan_manifest.toml")):
            with self.subTest(template=template), patch.object(game, "sha256", return_value=digest):
                self.assertEqual(game.validate_game(self.source), game.ROOT / template)
        (self.source / "Engine").rmdir()
        with patch.object(game, "sha256", return_value=game.JAPAN_GAME_HASH):
            with self.assertRaisesRegex(RuntimeError, "Missing game directory: Engine"):
                game.validate_game(self.source)

    def test_disc_manifests_keep_the_same_hooks_and_signatures(self):
        def contracts(name):
            text = (game.ROOT / name).read_text(encoding="utf-8")
            text = re.sub(r"#[^\n]*", "", text)
            text = re.sub(r"0x[0-9a-fA-F]+", "ADDRESS", text)
            return [line.strip() for line in text.splitlines() if line.strip()]
        self.assertEqual(contracts("lollipop_manifest.toml"), contracts("lollipop_japan_manifest.toml"))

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
