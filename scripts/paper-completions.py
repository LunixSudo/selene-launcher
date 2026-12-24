"""Build the optional console plugin against Paper 1.21.4, build 232, with JDK 21."""

import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import time
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
MAIN = ROOT / "integrations/paper/src/main"
PAPER_SHA256 = "5ee4f542f628a14c644410b08c94ea42e772ef4d29fe92973636b6813d4eaffc"
PAPER_SIZE = 51_437_498
PAPER_URL = f"https://fill-data.papermc.io/v1/objects/{PAPER_SHA256}/paper-1.21.4-232.jar"


def download_paper(destination: Path) -> None:
    request = urllib.request.Request(PAPER_URL, headers={
        "User-Agent": "SeleneLauncher/0.1.0 (+https://github.com/LunixSudo/selene-launcher)"
    })
    for attempt in range(3):
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                data = response.read(PAPER_SIZE + 1)
            if len(data) != PAPER_SIZE:
                raise ValueError("Unexpected Paper server size")
            destination.write_bytes(data)
            return
        except OSError:
            if attempt == 2:
                raise
            time.sleep(2 ** attempt)


def compile_plugin(paper: Path, compiler: str, temp: Path) -> Path:
    with paper.open("rb") as source:
        digest = hashlib.sha256()
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
        if digest.hexdigest() != PAPER_SHA256:
            raise ValueError("Expected the original Paper 1.21.4 build 232 server JAR")
        libraries = []
        with zipfile.ZipFile(source) as bundle:
            for name in bundle.namelist():
                if not name.startswith("META-INF/libraries/") or not name.endswith(".jar"):
                    continue
                if "/io/papermc/paper/paper-api/" not in name and "/net/kyori/" not in name:
                    continue
                library = temp / Path(name).name
                library.write_bytes(bundle.read(name))
                libraries.append(str(library))
    classes = temp / "classes"
    subprocess.run(
        [
            compiler, "--release", "8", "-encoding", "UTF-8", "-proc:none",
            # JDK 21 warns about targeting Java 8, which older Paper servers still use.
            "-Xlint:deprecation,unchecked,-options", "-Werror", "-classpath", os.pathsep.join(libraries),
            "-d", str(classes), *sorted((MAIN / "java").rglob("*.java")),
        ],
        check=True,
    )
    return classes


def build(paper: Path | None, compiler: str) -> Path:
    target = ROOT / "target/SeleneCompletions.jar"
    target.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent) as work:
        temp = Path(work)
        if paper is None:
            paper = temp / "paper.jar"
            download_paper(paper)
        classes = compile_plugin(paper, compiler, temp)
        files = {
            "plugin.yml": MAIN / "resources/plugin.yml",
            "META-INF/LICENSE": ROOT / "LICENSE",
        }
        for file in classes.rglob("*.class"):
            files[file.relative_to(classes).as_posix()] = file
        archive = temp / target.name
        with zipfile.ZipFile(archive, "w") as jar:
            for name, file in sorted(files.items()):
                entry = zipfile.ZipInfo(name, (2025, 1, 1, 0, 0, 0))
                entry.create_system = 3
                entry.external_attr = 0o100644 << 16
                jar.writestr(entry, file.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
        archive.replace(target)
    return target


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paper", type=Path, nargs="?")
    parser.add_argument("--download", action="store_true", help="Download the pinned server for compilation")
    parser.add_argument("--javac", default="javac")
    args = parser.parse_args()
    if args.download == (args.paper is not None):
        parser.error("Provide either an existing Paper JAR or --download")
    print(build(args.paper, args.javac))
