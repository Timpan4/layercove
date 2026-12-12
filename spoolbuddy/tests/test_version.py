"""The hardware daemon reports the service package version, even without the old backend."""

import runpy
import shutil
from pathlib import Path

import daemon
import pytest


@pytest.mark.parametrize(
    ("manifest", "version"),
    [
        ("[dependencies.foo]\nversion='1'\n[package]\nversion = \"2.7.3-rc.2\" # release\n", "2.7.3-rc.2"),
        ("[package]\nname = 'layercove-rs'\n[dependencies.foo]\nversion = '12'\n", "0.0.0"),
        (None, "0.0.0"),
    ],
)
def test_daemon_version(tmp_path, manifest, version):
    module = tmp_path / "spoolbuddy/daemon/__init__.py"
    module.parent.mkdir(parents=True)
    shutil.copyfile(Path(daemon.__file__), module)
    old = tmp_path / "backend/app/core/config.py"
    old.parent.mkdir(parents=True)
    old.write_text('APP_VERSION = "0.1.0"\n', encoding="utf-8")
    if manifest is not None:
        cargo = tmp_path / "rust/layercove-rs/Cargo.toml"
        cargo.parent.mkdir(parents=True)
        cargo.write_text(manifest, encoding="utf-8")

    assert runpy.run_path(str(module))["__version__"] == version
