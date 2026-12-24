"""Generate the test pattern (or read the source MP4) and verify both CedarC inputs."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile


EXPECTED = (
    (228735, "27a04aa9d4cb0e1ad3228ed59508620f1158a5faeb3c659a2c981f8817c5d033"),
    (606529, "e0efd3f4f1d7ceffcd252b046961861004ac7f12ec4047d0e73c54e7c9d719e9"),
)


def generate(path):
    subprocess.run([
        "ffmpeg", "-nostdin", "-hide_banner", "-v", "warning", "-n",
        "-filter_threads", "2", "-f", "lavfi", "-i",
        "testsrc2=size=1920x1080:rate=30,noise=all_seed=144:alls=24:allf=t+u",
        "-frames:v", "180", "-an", "-c:v", "mpeg2video", "-profile:v", "4",
        "-level:v", "4", "-threads:v", "4", "-pix_fmt", "yuv420p", "-g", "30",
        "-bf", "2", "-b:v", "73M", "-maxrate", "80M", "-bufsize", "9M",
        "-f", "mp4", str(path),
    ], check=True)


def extract(path):
    probe = subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-read_intervals", "%+#2",
        "-show_entries", "packet=pos,size", "-of", "json", str(path),
    ])
    packets = json.loads(probe)["packets"]
    if len(packets) != len(EXPECTED):
        raise SystemExit("需要两个视频包。")
    verified = []
    with path.open("rb") as stream:
        for i, (packet, (size, expected_sha)) in enumerate(zip(packets, EXPECTED), 1):
            stream.seek(int(packet["pos"]))
            data = stream.read(int(packet["size"]))
            digest = hashlib.sha256(data).hexdigest()
            if len(data) != size or digest != expected_sha:
                raise SystemExit(f"AU{i} 与板测输入不同：{len(data)} B，SHA-256 {digest}")
            verified.append(data)
    return verified


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="从已有 MP4 提取，否则用 FFmpeg 生成")
    parser.add_argument("--out", type=Path, default=Path("."), help="输出目录")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        path = args.source
        if path is None:
            path = Path(tmp) / "source.mp4"
            generate(path)
        data = extract(path)
    args.out.mkdir(parents=True, exist_ok=True)
    for i, packet in enumerate(data, 1):
        dest = args.out / f"au{i}.bin"
        dest.write_bytes(packet)
        print(f"{hashlib.sha256(packet).hexdigest()}  {dest}  ({len(packet)} B)")


if __name__ == "__main__":
    main()
