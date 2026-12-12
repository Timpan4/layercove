"""Run the Pi installer with a disposable checkout, fake OS and synthetic kiosk keys."""

import configparser
import shlex
import shutil
import subprocess
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[1] / "install/install.sh"
IMAGE = "ghcr.io/timpan4/layercove:latest"

# Only the commands linked into tmp_path/bin are reachable. No root, Pi,
# package manager, Git, network, Podman, Chromium or systemd access.
DRY_RUN = r"""
source "$1"
shift
SYSTEMD_DIR="$PWD"
SERVER_ROOT="$PWD-state"
UPDATE_HELPER="$PWD/bin/spoolbuddy-update-checkout"
for step in check_root check_raspberry_pi check_raspberry_pi_os detect_python \
    enable_spi enable_i2c configure_boot_config install_system_packages \
    install_wifi_safeguard upgrade_system_packages strip_services strip_packages \
    create_spoolbuddy_user download_spoolbuddy setup_spoolbuddy_venv \
    ensure_kiosk_env_access setup_ssh_key chown chgrp reboot; do
    eval "$step() { :; }"
done
id() { case "$1" in -u) echo 881;; -g) echo 882;; esac; }
dpkg() { echo "${ARCH:-arm64}"; }
hostname() { echo 192.0.2.1; }
setup_kiosk() { write_kiosk_launcher "$PWD/launch"; }
run_with_progress() { shift; "$@"; }
systemctl() { [[ "$1" != is-active ]]; }
main --yes --path "$PWD" "$@"
"""

# Model persistent container storage, one-use key issuance and the
# container log sink independently of stdout captured by the installer.
PODMAN = r"""#!/bin/bash
set -eu
if [[ $1 == pull ]]; then
    echo "${!#}" > pulled
    exit 0
fi
[[ $1 == run ]]
shift
declare -A env mounts
log=journal
while [[ $1 == -* ]]; do
    case "$1" in
        --env-file=*) [[ "${1#*=}" == "$PWD-state/.env" ]] && [[ -f "$PWD-state/.env" ]] || exit 1;;
        --volume=*) value=${1#*=}; mounts[${value#*:}]=${value%%:*};;
        --env=*) value=${1#*=}; env[${value%%=*}]=${value#*=};;
        --log-driver=*) log=${1#*=};;
    esac
    shift
done
[[ "$1" == "$(cat pulled)" ]]
shift
data=${mounts[${env[DATA_DIR]}]}
[[ "${env[DATA_DIR]}" == "$PWD/data" && "$data" == "$PWD-state/data" && "${mounts[/data]}" == "$data" ]]
[[ "${mounts[/data/logs]}" == "$PWD-state/logs" && "${mounts[$PWD/data/logs]}" == "$PWD-state/logs" ]]
[[ "${env[PUID]}:${env[PGID]}" == 881:882 ]]
if [[ $# == 0 ]]; then
    [[ -f "$data/layercove.db" ]]
    echo "${env[PORT]}" > serving
    exit 0
fi
[[ "$1 $2" == "/app/layercove-rs kiosk-bootstrap" ]]
if [[ -f "$data/layercove.db" && "${3:-}" != --force ]]; then exit 1; fi
echo provisioned > "$data/layercove.db"
echo "${RESULT:-bb_synthetic}"
if [[ $log != none ]]; then echo "${RESULT:-bb_synthetic}" >> journal; fi
"""


@pytest.fixture
def pi(tmp_path):
    (tmp_path / "spoolbuddy").mkdir()
    commands = tmp_path / "bin"
    commands.mkdir()
    for name in ["bash", "cat", "stat", "realpath", "chmod", "dirname", "grep", "mkdir", "mktemp", "mv", "sed", "seq", "tail", "tr", "awk"]:
        (commands / name).symlink_to(shutil.which(name))
    for name, script in {
        "podman": PODMAN,
        "curl": "#!/bin/bash\nexit 0",
        "rm": "#!/bin/bash\nexit 0",
        "chromium": '#!/bin/bash\necho "${!#}" > opened',
    }.items():
        (commands / name).write_text(script, encoding="utf-8")
        (commands / name).chmod(0o755)

    def run(*args, **env):
        return subprocess.run(
            args,
            check=False,
            cwd=tmp_path,
            env={"PATH": str(commands), **env},
            text=True,
            capture_output=True,
            timeout=10,
        )

    return run


def install(pi, *args, **env):
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", *args, **env)
    assert result.returncode == 0, result.stdout + result.stderr
    return result.stdout + result.stderr


def test_companion_uses_current_config_only(pi, tmp_path):
    output = install(pi, "spoolbuddy", "--bambuddy-url", "http://remote:8000", "--api-key", "bb_remote")
    assert "bb_remote" not in output
    assert "https://github.com/Timpan4/layercove.git" in output
    assert not (tmp_path / "pulled").exists()
    env = tmp_path / "spoolbuddy/.env"
    assert env.stat().st_mode & 0o777 == 0o640
    assert "bb_remote" not in (tmp_path / "launch").read_text()
    env.write_text("SPOOLBUDDY_BACKEND_URL=http://new:8123/\nSPOOLBUDDY_API_KEY=bb_updated\n")
    assert pi("bash", "launch").returncode == 0
    assert (tmp_path / "opened").read_text().strip() == "http://new:8123/spoolbuddy?token=bb_updated"
    env.unlink()
    assert pi("bash", "launch").returncode != 0


def test_full_bootstrap_and_service_share_storage(pi, tmp_path):
    state = tmp_path.with_name(tmp_path.name + "-state")
    state.mkdir()
    (state / ".env").write_text("TZ=UTC\n")
    (state / ".env").chmod(0o600)
    output = install(pi, "full", "--port", "8123")
    assert "bb_synthetic" not in output
    assert not (tmp_path / "journal").exists()
    assert (tmp_path / "pulled").read_text().strip() == IMAGE
    assert (state / ".env").read_text() == "TZ=UTC\n"
    env = tmp_path / "spoolbuddy/.env"
    assert "SPOOLBUDDY_API_KEY=bb_synthetic\n" in env.read_text()
    assert pi("bash", "launch").returncode == 0
    assert (tmp_path / "opened").read_text().strip() == "http://localhost:8123/spoolbuddy?token=bb_synthetic"

    unit = configparser.ConfigParser(interpolation=None)
    unit.read(tmp_path / "bambuddy.service")
    program, *args = shlex.split(unit["Service"]["ExecStart"])
    assert Path(program).name == "podman"
    result = pi("podman", *args)
    assert result.returncode == 0, result.stderr
    assert (tmp_path / "serving").read_text().strip() == "8123"

    # An image update must not reset calibration settings or rotate the key.
    with env.open("a") as out:
        out.write("SPOOLBUDDY_DEVICE_ID=sb-pi\n")
    install(pi, "full", "--image", "example.test/layercove:next", RESULT="bb_unwanted")
    assert (tmp_path / "pulled").read_text().strip() == "example.test/layercove:next"
    assert "SPOOLBUDDY_API_KEY=bb_synthetic\n" in env.read_text()
    assert "SPOOLBUDDY_DEVICE_ID=sb-pi\n" in env.read_text()
    install(pi, "full", "--rotate-kiosk-key", RESULT="bb_rotated")
    assert "SPOOLBUDDY_API_KEY=bb_rotated\n" in env.read_text()


@pytest.mark.parametrize(("args", "arch"), [([], "armhf"), (["--port", "65536"], "arm64")])
def test_invalid_full_setup_stops_before_writing(pi, tmp_path, args, arch):
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", "full", *args, ARCH=arch)
    assert result.returncode != 0
    assert not (tmp_path / "spoolbuddy/.env").exists()
    assert not (tmp_path / "pulled").exists()


def test_failed_provisioning_preserves_config(pi, tmp_path):
    env = tmp_path / "spoolbuddy/.env"
    env.write_text("SPOOLBUDDY_API_KEY=bb_previous\n")
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", "full", RESULT="bb_private\nnoise")
    assert result.returncode != 0
    assert "bb_private" not in result.stdout + result.stderr
    assert env.read_text() == "SPOOLBUDDY_API_KEY=bb_previous\n"
    assert (tmp_path.with_name(tmp_path.name + "-state") / "data/layercove.db").exists()


def test_legacy_database_prevents_implicit_replacement(pi, tmp_path):
    legacy = tmp_path / "data/bambuddy.db"
    legacy.parent.mkdir()
    legacy.write_bytes(b"synthetic legacy data")
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", "full")
    assert result.returncode != 0
    assert "DATABASE_URL" in result.stdout + result.stderr
    assert not (tmp_path / "pulled").exists()
    assert legacy.read_bytes() == b"synthetic legacy data"

@pytest.mark.parametrize("entry", ["data", "logs", ".env"])
def test_full_rejects_checkout_state_before_changes(pi, tmp_path, entry):
    source = tmp_path / entry
    if entry == ".env":
        source.write_text("TZ=UTC")
    else:
        source.mkdir()
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", "full")
    assert result.returncode != 0
    assert "migration" in result.stdout.lower()
    assert source.exists()
    assert not (tmp_path / "pulled").exists()


@pytest.mark.parametrize("entry", ["data", "logs", ".env"])
def test_full_refuses_linked_server_inputs(pi, tmp_path, entry):
    state = tmp_path.with_name(tmp_path.name + "-state")
    state.mkdir()
    (state / entry).symlink_to(tmp_path / "missing")
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", "full")
    assert result.returncode != 0
    assert not (tmp_path / "pulled").exists()


def test_remote_update_uses_custom_checkout(pi, tmp_path):
    install(pi, "spoolbuddy", "--bambuddy-url", "http://remote:8000", "--api-key", "bb_remote")
    git = tmp_path / "bin/git"
    git.write_text('#!/bin/bash\nprintf "%s %s\\n" "$PWD" "$*" >> "$PATH/operations"\n')
    git.chmod(0o755)
    helper = tmp_path / "bin/spoolbuddy-update-checkout"
    assert helper.is_file()
    for operation in ["fetch", "apply"]:
        result = pi("bash", "-c", 'cd / && "$1" "$2" main', "bash", helper, operation)
        assert result.returncode == 0, result.stderr
    assert (tmp_path / "bin/operations").read_text().splitlines() == [
        f"{tmp_path} fetch origin main",
        f"{tmp_path} checkout main",
        f"{tmp_path} merge --ff-only FETCH_HEAD",
    ]

@pytest.mark.parametrize("entry", ["data", "logs"])
def test_full_rejects_writable_server_inputs(pi, tmp_path, entry):
    state = tmp_path.with_name(tmp_path.name + "-state")
    directory = state / entry
    directory.mkdir(parents=True)
    directory.chmod(0o777)
    result = pi("bash", "-c", DRY_RUN, "bash", SCRIPT, "--mode", "full")
    assert result.returncode != 0
    assert not (tmp_path / "pulled").exists()
