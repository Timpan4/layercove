import re
from pathlib import Path


def _read_app_version() -> str:
    """Report the Rust service version without requiring tomllib on Python 3.10."""
    manifest = Path(__file__).resolve().parents[2] / "rust" / "layercove-rs" / "Cargo.toml"
    try:
        lines = manifest.read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeDecodeError):
        return "0.0.0"

    in_package = False
    for line in lines:
        line = line.partition("#")[0].strip()
        if line.startswith("["):
            in_package = line == "[package]"
        elif in_package and (match := re.fullmatch(r"""version\s*=\s*(["'])([^"']+)\1""", line)):
            return match.group(2)
    return "0.0.0"


__version__ = _read_app_version()
