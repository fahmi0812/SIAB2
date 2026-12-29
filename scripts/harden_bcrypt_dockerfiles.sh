#!/usr/bin/env bash
set -euo pipefail

harden_dockerfile() {
  local file=$1
  [[ -f "$file" ]] || return 0

  if grep -Eq 'apt-get install -y' "$file" && ! grep -Fq -- '--no-install-recommends' "$file"; then
    sed -i 's/apt-get install -y/apt-get install -y --no-install-recommends/' "$file"
  fi

  if ! grep -Eq '^[[:space:]]*USER[[:space:]]+' "$file"; then
    printf '\nUSER node\n' >> "$file"
  fi
}

bcrypt_dir=${1:-apps/api/node_modules/bcrypt}
harden_dockerfile "$bcrypt_dir/Dockerfile"
harden_dockerfile "$bcrypt_dir/Dockerfile-alpine"
