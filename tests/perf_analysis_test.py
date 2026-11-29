"""Regression checks for complete frames, optional counters and phase boundaries."""

from pathlib import Path
import tempfile
import unittest

from scripts.frames import measure

HEADER = "frame_time_us,draw_calls,command_buffer_stalls,pipeline_cache_misses,texture_cache_misses"


class FrameAnalysisTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="lollipop-frames-")
        self.addCleanup(self.temporary.cleanup)
        self.path = Path(self.temporary.name) / "frames [1].csv"

    def write(self, header, rows):
        self.path.write_text(header + "\n" + rows, encoding="utf-8")

    def test_partial_tail_and_recent_range(self):
        self.write(HEADER, "10000,10,0,0,0\n20000,20,1,0,0\n30000,30,2,1,3\n40000,40,3,0,0\n99999")
        result = measure(self.path, after_frame=1, last_frames=2)
        for key, value in {"TotalFrames": 4, "Samples": 2, "MeanMs": 35, "P99Ms": 40, "GPUWaits": 5, "PipelineMisses": 1}.items():
            self.assertEqual(result[key], value, key)
        for key in ("MeanGPUFenceWaitMs", "MaxTextureCacheMB", "TextureEvictions", "NoEffectDrawsSkipped"):
            self.assertIsNone(result[key])

    def test_optional_counters(self):
        self.write(HEADER + ",command_buffer_wait_us,texture_cache_memory_mb,texture_cache_evictions,draw_calls_skipped_no_effect",
                   "20000,20,1,0,0,3000,512,3,100\n30000,30,2,0,0,7000,448,5,200\n")
        result = measure(self.path)
        for key, value in {"MeanGPUFenceWaitMs": 5, "MaxTextureCacheMB": 512, "TextureEvictions": 8, "NoEffectDrawsSkipped": 300}.items():
            self.assertEqual(result[key], value)
        with self.assertRaisesRegex(ValueError, "timestamped"):
            measure(self.path, start_host_us=1, end_host_us=2)

    def test_only_whole_intervals_inside_the_phase(self):
        self.write("host_us," + HEADER + ",prompt_hash_bytes",
                   "9000,8000,0,0,0,0,1\n18000,9000,0,0,0,0,2\n28000,10000,0,0,0,0,4\n41000,13000,0,0,0,0,8\n48000,7000,0,0,0,0,16\n51000")
        result = measure(self.path, start_host_us=10000, end_host_us=41000, target_fps=90)
        self.assertEqual(result["Samples"], 2)
        self.assertEqual(result["OverBudgetPercent"], 50)
        self.assertEqual(result["PromptHashBytes"], 12)
        self.assertIsNone(result["PromptCandidates"])

    def test_invalid_or_empty_ranges(self):
        self.write(HEADER, "0,0,0,0,0\n")
        with self.assertRaisesRegex(ValueError, "No complete frame"):
            measure(self.path)
        with self.assertRaisesRegex(ValueError, "Invalid frame window"):
            measure(self.path, start_host_us=2, end_host_us=1)
