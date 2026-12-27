"""Bundle the standalone Windows exercise. Run from a development checkout."""
import argparse
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("exe", type=Path)
parser.add_argument("output", type=Path)
args = parser.parse_args()
if args.exe.read_bytes()[:2] != b"MZ":
    raise ValueError("Expected Windows executable")
paths = [ROOT / "public/js" / name for name in ("atlas.js", "render.js")]
for directory in ("assets", "v2"):
    paths.extend(sorted(p for p in (ROOT / "public" / directory).rglob("*")
                        if p.is_file() and p.suffix.lower() in {".svg", ".png", ".json", ".css", ".js", ".html"}))
with ZipFile(args.output, "w", ZIP_DEFLATED, compresslevel=9) as bundle:
    bundle.write(args.exe, "session-server.exe")
    bundle.write(ROOT / "docs/v2/PLAY.md", "README.txt")
    bundle.write(ROOT / "docs/v2/finish/PLAYTEST_HANDOFF.md", "PLAYTEST_HANDOFF.txt")
    bundle.write(ROOT / "tools/measure_v2.ps1", "measure.ps1")
    bundle.write(ROOT / "tools/review_v2.ps1", "review-playtest.ps1")
    bundle.write(ROOT / "tools/start_lan_v2.ps1", "start-lan.ps1")
    launcher = '@echo off\r\ncd /d "%~dp0"\r\npowershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0start-lan.ps1"\r\nif errorlevel 1 pause\r\n'
    bundle.writestr("start.bat", launcher)
    bundle.writestr("start-lan.bat", launcher)
    bundle.writestr("start-local.bat", '@echo off\r\ncd /d "%~dp0"\r\necho Open http://127.0.0.1:8088/v2/?v=b5ui in your browser.\r\nsession-server.exe\r\nif errorlevel 1 pause\r\n')
    for path in paths:
        bundle.write(path, path.relative_to(ROOT).as_posix())
with ZipFile(args.output) as bundle:
    if bundle.testzip() is not None:
        raise ValueError("Invalid archive")
print(args.output, args.output.stat().st_size, "bytes")
