"""Verify Android deployment without a device or a real disc."""

import argparse
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts import deploy_android, game


class AndroidDeploymentTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="lollipop-android-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve() / "disc [1] Ж"
        self.root.mkdir()
        self.apk = self.root / "test app.apk"
        self.apk.touch()
        self.parser = argparse.ArgumentParser()
        deploy_android.add_arguments(self.parser)
        self.adb = ["sdk folder/adb", "-s", "test-device"]
        runner = patch.object(deploy_android, "run")
        self.run = runner.start()
        self.addCleanup(runner.stop)

    def deploy(self, *extra):
        args = self.parser.parse_args(["--adb", self.adb[0], "--serial", self.adb[2],
                                       "--apk", str(self.apk), *extra])
        deploy_android.main(args)
        return [call.args[0] for call in self.run.call_args_list]

    def test_update_skips_disc_and_can_skip_launch(self):
        install = [*self.adb, "install", "-r", "--user", "0", self.apk]
        self.assertEqual(self.deploy("--no-start"), [install])
        self.run.reset_mock()
        install_again, start = self.deploy()
        self.assertEqual(install_again, install)
        self.assertEqual(start[:6], [*self.adb, "shell", "am", "start"])
        self.assertIn("-S", start)
        self.assertIn("org.lcrecomp.lollipop/dev.rexglue.app.ReXActivity", start)

    def test_invalid_disc_fails_before_install(self):
        with self.assertRaisesRegex(RuntimeError, "Missing default.xex"):
            self.deploy("--game-directory", str(self.root))
        self.run.assert_not_called()

    @patch.object(deploy_android, "validate_game")
    def test_existing_game_stops_transfer(self, _):
        def existing(command):
            if "shell" in command and f"[ -e {deploy_android.GAME} ]" in command[-1]:
                raise subprocess.CalledProcessError(1, command)

        self.run.side_effect = existing
        with self.assertRaises(subprocess.CalledProcessError):
            self.deploy("--game-directory", str(self.root))
        for call in self.run.call_args_list:
            self.assertNotIn("push", call.args[0])
            self.assertNotIn("start", call.args[0])

    @patch.object(game, "sha256", return_value=game.GAME_HASH)
    def test_only_disc_data_is_staged_before_launch(self, _):
        (self.root / "default.xex").touch()
        for folder in ("AshGame", "Engine", "user"):
            (self.root / folder).mkdir()
        commands = self.deploy("--game-directory", str(self.root))
        push = next(cmd for cmd in commands if "push" in cmd)
        self.assertCountEqual(push[4:-1], [self.root / name for name in ("default.xex", "AshGame", "Engine")])
        self.assertNotEqual(push[-1], deploy_android.GAME)
        self.assertIn(f"mkdir -p {push[-1]}/Engine/Splash/Xbox360", commands[-2][-1])
        self.assertIn(f"mv -nT {push[-1]} {deploy_android.GAME}", commands[-2][-1])
        self.assertIn("start", commands[-1])

    @patch.object(deploy_android, "validate_game")
    def test_failed_push_leaves_staging_and_never_launches(self, _):
        def fail_push(command):
            if "push" in command:
                raise subprocess.CalledProcessError(1, command)

        self.run.side_effect = fail_push
        with self.assertRaisesRegex(RuntimeError, "partial files"):
            self.deploy("--game-directory", str(self.root))
        self.assertIn("push", self.run.call_args.args[0])
