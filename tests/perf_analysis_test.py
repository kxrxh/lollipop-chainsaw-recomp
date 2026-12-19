"""Regression checks for complete frames, optional counters and phase boundaries."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from scripts.frames import measure
from scripts.live_settings import check_frame_rate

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
        for key in ("MeanGPUFenceWaitMs", "MaxTextureCacheMB", "TextureEvictions", "NoEffectDrawsSkipped",
                    "CopyExports", "CpuMirroredCopyExports", "MemexportReadbacks", "MemexportReadbackMiB",
                    "MemexportReadbackFailures"):
            self.assertIsNone(result[key])

    def test_memexport_copies_and_synchronous_readbacks(self):
        self.write(HEADER + ",copy_export_draws,copy_export_cpu_mirrors,memexport_readbacks,memexport_readback_bytes,memexport_sync_us,memexport_readback_failures",
                   "20000,100,1,0,0,80,79,1,4096,3000,0\n30000,200,2,0,0,160,158,2,8192,7000,1\n")
        result = measure(self.path)
        for key, value in {"CopyExports": 240, "CpuMirroredCopyExports": 237,
                           "MemexportReadbacks": 3, "MemexportReadbackMiB": 0.012,
                           "MemexportReadbackFailures": 1, "MeanMemexportFenceWaitMs": 5}.items():
            self.assertEqual(result[key], value, key)

    def test_nearest_rank_on_exact_boundaries(self):
        for samples, percentile in ((2, 50), (20, 95), (100, 99)):
            self.write(HEADER, "10000,0,0,0,0\n" * (samples - 1) + "100000,0,0,0,0\n")
            result = measure(self.path)
            self.assertEqual(result[f"P{percentile}Ms"], 10)
            self.assertEqual(result["MaxMs"], 100)

    def test_native_gpu_wait_counter(self):
        self.write(HEADER + ",gpu_wait_us", "20000,20,1,0,0,3000\n30000,30,2,0,0,7000\n")
        self.assertEqual(measure(self.path)["MeanGPUFenceWaitMs"], 5)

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

    def test_phase_waits_for_a_partial_row_to_finish(self):
        self.write("host_us," + HEADER, "1000,1000,0,0,0,0\n2000,10")

        def finish(_):
            with self.path.open("a", encoding="utf-8") as stream:
                stream.write("00,0,0,0,0\n")

        with patch("scripts.frames.time.sleep", side_effect=finish):
            result = measure(self.path, start_host_us=0, end_host_us=2000)
        self.assertEqual((result["Samples"], result["TotalFrames"]), (2, 2))
        self.assertEqual(result["MeanMs"], 1)

    def test_live_cap_uses_fresh_frame_intervals(self):
        for fps, wrong_cap in ((30, 60), (60, 30)):
            delta = round(1_000_000 / fps)
            self.write("host_us," + HEADER, "100000,100000,0,0,0,0\n" +
                       "".join(f"{500000 + i * delta},{delta},0,0,0,0\n" for i in range(1, fps + 2)))
            with patch("scripts.live_settings.time.perf_counter_ns", return_value=0):
                check_frame_rate(self.path, fps)
                with self.assertRaisesRegex(RuntimeError, "measured"):
                    check_frame_rate(self.path, wrong_cap)
