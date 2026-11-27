#!/usr/bin/env python3
"""执行固定提交的官方测试，失败、不支持和超时分别留证，不把部分验收标成完整。"""
import concurrent.futures
import datetime
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path


def main():
    root = Path(__file__).resolve().parent.parent
    suite = root / "corpus/spec-core"
    manifest = json.loads((suite / "manifest.json").read_text())
    indexed = {item["path"]: item for item in manifest["files"]}
    paths = [Path(path).resolve() for path in sys.argv[1:]] if len(sys.argv) > 1 else sorted(suite.rglob("*.wast"))
    for path in paths:
        row = indexed[str(path.relative_to(suite))]
        if hashlib.sha256(path.read_bytes()).hexdigest() != row["sha256"]:
            raise SystemExit(f"test source hash mismatch: {path}")
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    output = root / "artifacts" / ("spec-" + stamp)
    (output / "bin").mkdir(parents=True)
    binary = output / "bin/conformance"
    shutil.copy2(root / "target/debug/examples/conformance", binary)
    shutil.copy2(__file__, output / "replay.py")
    shutil.copy2(suite / "manifest.json", output / "manifest.json")
    shutil.copy2(suite / "LICENSE", output / "LICENSE")

    def execute(path):
        name = str(path.relative_to(suite)).replace("/", "--")
        command = [str(binary), str(path)]
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=60)
            (output / (name + ".stdout.jsonl")).write_text(result.stdout)
            (output / (name + ".stderr.txt")).write_text(result.stderr)
            events = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
            summary = next((row for row in reversed(events) if row.get("kind") == "wast_summary"), None)
            return {"file": str(path.relative_to(root)), "command": command, "exit_code": result.returncode, "summary": summary}
        except subprocess.TimeoutExpired as error:
            (output / (name + ".stdout.jsonl")).write_bytes(error.stdout or b"")
            (output / (name + ".stderr.txt")).write_bytes(error.stderr or b"")
            return {"file": str(path.relative_to(root)), "command": command, "timeout_seconds": 60, "summary": None}

    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        records = list(pool.map(execute, paths))
    summary = {
        "revision": manifest["revision"], "files": records, "total_files": len(records),
        "complete_files": sum(bool(row["summary"] and row["summary"]["full_complete"]) for row in records),
        "passed": sum((row["summary"] or {}).get("passed", 0) for row in records),
        "failed": sum((row["summary"] or {}).get("failed", 0) for row in records),
        "unsupported": sum((row["summary"] or {}).get("unsupported", 0) for row in records),
        "full_core_complete": len(records) == len(indexed) and all(row["summary"] and row["summary"]["full_complete"] for row in records),
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
    }
    (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({"artifact": str(output), **{key: value for key, value in summary.items() if key != "files"}}))
    return int(not summary["full_core_complete"])


if __name__ == "__main__":
    raise SystemExit(main())
