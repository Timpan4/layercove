#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
./test_frontend.sh
./test_backend.sh --full
./test_docker.sh
./test_security.sh --full
