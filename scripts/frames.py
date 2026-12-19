"""Summarize complete frames or a timestamp window from an SDK frame CSV."""

from collections import deque
import csv
import json
from pathlib import Path
import statistics
import time


def measure(path, after_frame=0, last_frames=600, start_host_us=None, end_host_us=None, target_fps=None):
    window = start_host_us is not None or end_host_us is not None
    if window and (start_host_us is None or end_host_us is None or start_host_us < 0 or start_host_us >= end_host_us):
        raise ValueError("Invalid frame window.")
    if after_frame < 0 or last_frames < 1:
        raise ValueError("Frame counts must be nonnegative and --last-frames must be positive.")
    rows = deque(maxlen=None if window else last_frames)
    total = 0
    waiting = window
    with Path(path).open(encoding="utf-8") as stream:
        header = stream.readline()
        if not header.endswith("\n"):
            raise ValueError("Frame log has no complete header.")
        fields = next(csv.reader([header]))
        if window and not {"host_us", "frame_time_us"}.issubset(fields):
            raise ValueError("Phase timing requires a timestamped SDK frame log.")

        def complete_lines():
            deadline = time.monotonic() + 5
            line = ""
            while True:
                line += stream.readline()
                if line.endswith("\n"):
                    yield line
                    line = ""
                elif not waiting:
                    return
                elif time.monotonic() >= deadline:
                    raise RuntimeError("Frame log did not reach the end of the phase.")
                else:
                    time.sleep(0.1)

        for row in csv.DictReader(complete_lines(), fieldnames=fields):
            total += 1
            if window:
                timestamp = int(row["host_us"])
                waiting = timestamp < end_host_us
                if timestamp > end_host_us or timestamp - int(row["frame_time_us"]) < start_host_us:
                    continue
            elif total <= after_frame:
                continue
            rows.append(row)
    rows = [r for r in rows if float(r["frame_time_us"]) > 0]
    if not rows:
        raise ValueError("No complete frame samples in the selected range.")
    times = sorted(float(r["frame_time_us"]) / 1000 for r in rows)
    mean = statistics.mean(times)

    def values(name):
        return [float(r[name]) for r in rows]

    def optional(name, operation, divisor=1, digits=None):
        if name not in rows[0]:
            return None
        result = operation(values(name)) / divisor
        return round(result, digits) if digits is not None else result

    result = {"TotalFrames": total, "Samples": len(times), "MeanMs": round(mean, 3),
              "EffectiveFPS": round(1000 / mean, 2), "TargetFPS": target_fps,
              "OverBudgetPercent": round(100 * sum(t > 1000 / target_fps for t in times) / len(times), 2) if target_fps else None,
              # Nearest rank is one-based. Convert to an index after rounding up.
              **{f"P{p}Ms": times[(len(times) * p - 1) // 100] for p in (50, 95, 99)},
              "MaxMs": times[-1], **{f"Over{ms}Ms": sum(t > ms for t in times) for ms in (20, 25, 50)},
              "MeanDrawCalls": round(statistics.mean(values("draw_calls")), 1),
              "GPUWaits": sum(values("command_buffer_stalls")),
              "MeanGPUFenceWaitMs": optional("gpu_wait_us" if "gpu_wait_us" in fields else "command_buffer_wait_us",
                                             statistics.mean, 1000, 3),
              "PipelineMisses": sum(values("pipeline_cache_misses")),
              "TextureMisses": sum(values("texture_cache_misses")),
              "MaxTextureCacheMB": optional("texture_cache_memory_mb", max),
              "TextureEvictions": optional("texture_cache_evictions", sum),
              "NoEffectDrawsSkipped": optional("draw_calls_skipped_no_effect", sum),
              "PromptCandidates": optional("prompt_candidates", sum),
              "PromptHashBytes": optional("prompt_hash_bytes", sum),
              "PromptReplacements": optional("prompt_replacements", sum),
              "MeanPromptMatchMs": optional("prompt_match_ns", statistics.mean, 1000000, 4),
              "MeanMemexportFenceWaitMs": optional("memexport_sync_us", statistics.mean, 1000, 3),
              "CopyExports": optional("copy_export_draws", sum),
              "CpuMirroredCopyExports": optional("copy_export_cpu_mirrors", sum),
              "MemexportReadbacks": optional("memexport_readbacks", sum),
              "MemexportReadbackFailures": optional("memexport_readback_failures", sum),
              "MemexportReadbackMiB": optional("memexport_readback_bytes", sum, 1024 * 1024, 3)}
    return result


def add_arguments(parser):
    parser.add_argument("path", type=Path)
    parser.add_argument("--after-frame", type=int, default=0)
    parser.add_argument("--last-frames", type=int, default=600)
    parser.add_argument("--start-host-us", type=int)
    parser.add_argument("--end-host-us", type=int)
    parser.add_argument("--target-fps", type=int, choices=(30, 60, 90, 120))


def main(args):
    print(json.dumps(measure(args.path, args.after_frame, args.last_frames, args.start_host_us,
                             args.end_host_us, args.target_fps), indent=2))
