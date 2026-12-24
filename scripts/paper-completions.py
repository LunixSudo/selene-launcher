"""Build the optional console plugin against Paper 1.21.4, build 232, with JDK 21."""

import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
MAIN = ROOT / "integrations/paper/src/main"
PAPER_SHA256 = "5ee4f542f628a14c644410b08c94ea42e772ef4d29fe92973636b6813d4eaffc"


def compile_plugin(paper: Path, compiler: str, temp: Path) -> Path:
    with paper.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != PAPER_SHA256:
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
            compiler, "--release", "21", "-encoding", "UTF-8", "-proc:none",
            "-Xlint:deprecation,unchecked", "-Werror", "-classpath", os.pathsep.join(libraries),
            "-d", str(classes), *sorted((MAIN / "java").rglob("*.java")),
        ],
        check=True,
    )
    return classes


def build(paper: Path, compiler: str) -> Path:
    target = ROOT / "target/SeleneCompletions.jar"
    target.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent) as work:
        temp = Path(work)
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
    parser.add_argument("paper", type=Path)
    parser.add_argument("--javac", default="javac")
    args = parser.parse_args()
    print(build(args.paper, args.javac))
