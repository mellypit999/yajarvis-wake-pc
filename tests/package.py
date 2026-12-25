"""Build-time packaging only. Run at project root, Python 3.11+."""
import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tomllib
import zipfile

manifest = json.loads(Path("plugin.json").read_text("utf-8"))
project = tomllib.loads(Path("Cargo.toml").read_text("utf-8"))["package"]
assert manifest["id"] == manifest["main"] == project["name"] == "wake-pc"
assert manifest["kind"] == "rust" and manifest["api"] == 1
assert manifest["version"] == project["version"]
assert manifest["category"] == "system" and manifest["actions"][0]["id"] == "check-settings"
settings = {s["key"]: s["default"] for s in manifest["settings"]}
assert settings == dict(armed=False, pcs="", default_pc="", burst=4, interval=2)
root = Path(os.getenv("CARGO_TARGET_DIR", "target"))
checksums = []
# Без аргумента — оба Linux-архива; `android-arm64` — отдельно, для Станций на Android.
android = sys.argv[1:] == ["android-arm64"]
assert android or not sys.argv[1:], "usage: package.py [android-arm64]"
for arch, target, bits, machine in [("android-arm64", "aarch64-linux-android", 2, 183)] if android else [
    ("arm64", "aarch64-unknown-linux-musl", 2, 183),
    ("armv7", "armv7-unknown-linux-musleabihf", 1, 40),
]:
    exe = (root / target / "release" / manifest["main"]).read_bytes()
    assert exe[:6] == b"\x7fELF" + bytes([bits, 1])
    assert struct.unpack_from("<H", exe, 18)[0] == machine
    offset = struct.unpack_from("<Q" if bits == 2 else "<I", exe, 32 if bits == 2 else 28)[0]
    size, count = struct.unpack_from("<HH", exe, 54 if bits == 2 else 42)
    assert count and size
    headers = [struct.unpack_from("<I", exe, offset + i*size)[0] for i in range(count)]
    # Android-бинарник загружает системный линкер (PT_INTERP), Linux-сборки статические.
    assert 1 in headers and (3 in headers) == android, "missing loadable segment or unexpected dynamic loader"
    for trial in [False, True]:
        metadata = dict(manifest, arch=arch)
        prefix = "jarvis-plugin"
        if trial:
            prefix = "parallel-test"
            metadata.update(id="wake-pc-test", main="wake-pc-test",
                            name="Проверка WoL · контрольный запуск",
                            description="Отдельный тест при активном Lua. Только фраза «контрольный запуск».",
                            provides=["commands"])
            metadata["settings"] = [dict(field) for field in manifest["settings"]]
            metadata["settings"][0]["hint"] = "Разрешите после проверки настроек. Оставьте старый Lua включённым."
        data = (json.dumps(metadata, ensure_ascii=False, indent=2)+"\n").encode()
        assert len(data) <= 256 * 1024 and len(data) + len(exe) <= 48 * 1024**2
        path = Path(f"{prefix}-{arch}.zip")
        with zipfile.ZipFile(path, "w") as archive:
            for name, content, mode in [("plugin.json", data, 0o100644), (metadata["main"], exe, 0o100700)]:
                entry = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
                entry.create_system = 3
                entry.external_attr = mode << 16
                archive.writestr(entry, content, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
        with zipfile.ZipFile(path) as archive:
            assert archive.namelist() == ["plugin.json", metadata["main"]]
            assert archive.testzip() is None and archive.read(metadata["main"]) == exe
            assert json.loads(archive.read("plugin.json")) == metadata
        assert path.stat().st_size <= 24 * 1024**2
        checksums.append(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n")
        print(f"{arch} ELF verified, {len(exe)} bytes. {path.name} {path.stat().st_size} bytes.")
Path("SHA256SUMS-android.txt" if android else "SHA256SUMS.txt").write_bytes("".join(checksums).encode("ascii"))
