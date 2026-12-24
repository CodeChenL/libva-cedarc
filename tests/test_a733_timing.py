"""Offline checks for timing, reference pixels, reporting and controller locking."""

import hashlib
import io
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import a733_ffmpeg_tail as ffmpeg
import a733_gst_board as board
import a733_gst_matrix as matrix
import a733_gst_pipeline as pipeline
import make_visible_reference as reference


class FFmpegTest(unittest.TestCase):
    def test_high_byte_reference_never_overwrites_an_existing_file(self):
        stream = b'{"streams":[{"codec_name":"hevc","width":2,"height":2,"pix_fmt":"p010le"}]}'
        raw = bytes((192, 0, 128, 1, 64, 2, 0, 3, 64, 4, 128, 5))
        with TemporaryDirectory() as tmp, patch.object(reference.subprocess, "check_output", return_value=stream), \
                patch.object(reference.subprocess, "Popen") as popen, patch("builtins.print"):
            out = Path(tmp) / "frame.sha256"
            proc = popen.return_value.__enter__.return_value
            proc.returncode = 0
            with patch.object(reference.sys, "argv", ["make_visible_reference.py", "source", str(out)]):
                proc.stdout = io.BytesIO(raw)
                reference.main()
                self.assertEqual(out.read_text(), hashlib.sha256(bytes(range(6))).hexdigest() + "\n")
                out.write_text("hardware reference\n")
                proc.stdout = io.BytesIO(raw)
                with self.assertRaisesRegex(SystemExit, "refusing to overwrite"):
                    reference.main()
                self.assertEqual(out.read_text(), "hardware reference\n")

    def test_repeated_reports_do_not_include_startup_or_teardown(self):
        lines = ("frame=1\nprogress=continue\n"
                 "frame=1497\nprogress=continue\nframe=1497\nprogress=continue\n"
                 "frame=1797\nprogress=continue\nframe=1797\nprogress=end\n")
        with patch.object(ffmpeg.time, "monotonic_ns", side_effect=[10**11, 10**11 + 5 * 10**9]):
            self.assertEqual(ffmpeg.measure(lines.splitlines(), 1797), 60)

    def test_incomplete_reports_have_no_score(self):
        start = ["frame=300", "progress=continue"]
        end = ["frame=600", "progress=end"]
        for report in (start, end, start + ["frame=599", "progress=end"],
                       ["frame=-1", "progress=continue"] + start + end,
                       ["frame=1"] + start + end, start + end + ["frame=601"],
                       start + ["frame=299", "progress=continue"] + end,
                       start + ["drop_frames=1"] + end, start + ["dup_frames=1"] + end):
            with self.subTest(report=report), self.assertRaises(ValueError):
                ffmpeg.measure(report, 600)


class MatrixTest(unittest.TestCase):
    def test_board_alias_uses_the_same_ip_for_ssh_and_flock(self):
        args = SimpleNamespace(board="radxa@cubie", ssh_config=None, host_key_alias="cubie")
        with patch.object(matrix.subprocess, "check_output", return_value="hostname board.local\n") as ssh, \
                patch.object(matrix.socket, "gethostbyname", return_value="192.0.2.3") as resolve:
            command = matrix.board_command(args)
        self.assertEqual(ssh.call_args.args[0][:2], ["ssh", "-G"])
        resolve.assert_called_once_with("board.local")
        self.assertEqual(command[:5], ["flock", "-x", "/tmp/opencode/remote-192.0.2.3",
                                       "ssh", "-oHostName=192.0.2.3"])
        self.assertIn("-oStrictHostKeyChecking=yes", command)
        self.assertEqual(command[-2], args.board)

    def test_filesink_window_is_measured_at_buffer_arrival(self):
        gst = SimpleNamespace(PadProbeType=SimpleNamespace(BUFFER=1),
                              PadProbeReturn=SimpleNamespace(OK=0))
        for frames, expected in [(120, [60, 120]), (600, [300, 600]), (1797, [1497, 1797])]:
            with self.subTest(frames=frames):
                pad = SimpleNamespace()
                def attach(kind, callback):
                    self.assertEqual(kind, 1)
                    pad.callback = callback
                    return 1
                pad.add_probe = attach
                result = dict(expected_frames=frames)
                pipeline.add_tail_probe(gst, pad, result)
                timestamps = []
                def now():
                    timestamps.append(result["timed_buffers"])
                    return 500_000_000_000 + timestamps[-1] * 10_000_000
                with patch.object(pipeline.time, "monotonic_ns", now):
                    for _ in range(frames):
                        self.assertEqual(pad.callback(pad, None), 0)
                self.assertEqual(timestamps, expected)
                self.assertEqual(result["tail_ns"], result["tail_intervals"] * 10_000_000)

    def score(self, **changes):
        row = dict(expected_frames=600, decoder="omxh264dec")
        counts = dict(rendered=600, dropped=0)
        probe = dict(caps="NV12", sink_read_probe=dict(bytes=6000, mapped=600, failed=0),
                     filesink_bytes_at_eos=6000)
        report = dict(probe=dict(pipeline=probe), runs=[])
        for i, seconds in enumerate((4, 3, 5), 1):
            pipe = dict(**counts, filesink_stats=counts, filesink_bytes_at_eos=6000,
                        caps="NV12", eos=True, null_ok=True, factory=row["decoder"],
                        timed_buffers=600, tail_intervals=300, tail_ns=seconds * 10**9)
            if i == 3:
                pipe.update(changes)
            trial = dict(run=i, pipeline=pipe, wait_exceeded_40s=False,
                         rc=0, irq_delta=dict(ve0=600, ve2=0))
            with patch.object(board, "stack_failure", return_value=None):
                board.score(row, report, trial)
            report["runs"].append(trial)
        board.finish(report)
        return report, matrix.format_side(report, row, None)

    def test_only_complete_windows_count(self):
        report, output = self.score()
        self.assertEqual(report["status"], "MEASURED")
        self.assertEqual((report["median_tail_fps"], report["min_tail_fps"]), (75, 60))
        self.assertIn("尾速（末 300 个间隔）", output)
        for missing in (dict(rendered=599), dict(timed_buffers=599), dict(dropped=1),
                        dict(tail_ns=0), dict(eos=False), dict(null_ok=False)):
            with self.subTest(**missing):
                report, output = self.score(**missing)
                self.assertEqual(report["status"], "FAIL")
                self.assertNotIn("median_tail_fps", report)
                self.assertNotIn("尾速", output)
        report, output = self.score(filesink_bytes_at_eos=0)
        self.assertEqual(report["status"], "DIAG")
        self.assertIn("尾速诊断", output)

    def test_legacy_wall_clock_is_never_a_tail_score(self):
        row = dict(status="MEASURED", runs=[dict(pipeline={}, wall_fps=10)] * 3)
        output = matrix.format_side(row, {}, None)
        self.assertIn("历史全程诊断", output)
        self.assertNotIn("尾速", output)


if __name__ == "__main__":
    unittest.main()
