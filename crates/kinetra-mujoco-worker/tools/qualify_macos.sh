#!/usr/bin/env bash
set -euo pipefail

DMG_SHA256="8410882d724c3637b935dc0482b0de90efed44b17bbcfcb4a165ee46285a4865"
FRAMEWORK_SHA256="9ce81586927bc230f33329e4938ff21c92abd6c22f465f191bc1d80d79b30ad3"
LICENSE_SHA256="cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30"
NOTICES_SHA256="8bd5b2f8c48a3b42f2a24338eca58302c92b0a297a02fa0ae679a5828790d252"
FIXTURE_SHA256="0cd97622ac45c42966a1b7df9baa6793e29a97920c0f44726574eaf8d6012294"
INSTALL_NAME="@rpath/mujoco.framework/Versions/A/libmujoco.3.12.0.dylib"
TEAM_IDENTIFIER="EQHXZ8M8AV"

if [[ $# -ne 2 ]]; then
  echo "usage: $0 /absolute/path/mujoco-3.12.0-macos-universal2.dmg /path/to/new/KinetraMuJoCo" >&2
  exit 64
fi

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64|Darwin-x86_64) ;;
  *)
    echo "qualification supports only macOS arm64 or x86_64" >&2
    exit 65
    ;;
esac

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
crate_dir=$(cd "$script_dir/.." && pwd -P)
repo_dir=$(cd "$crate_dir/../.." && pwd -P)
dmg_path=$1
output_arg=$2
if [[ ! -f "$dmg_path" || "$dmg_path" != /* ]]; then
  echo "the operator-supplied DMG must be an absolute regular-file path" >&2
  exit 66
fi
output_parent=$(cd "$(dirname "$output_arg")" && pwd -P)
output_path="$output_parent/$(basename "$output_arg")"
if [[ -e "$output_path" ]]; then
  echo "refusing to overwrite existing output: $output_path" >&2
  exit 67
fi

work_dir=$(mktemp -d "${TMPDIR:-/tmp}/kinetra-mujoco-qualify.XXXXXX")
mount_dir="$work_dir/mount"
target_dir="$work_dir/target"
link_dir="$work_dir/link/lib"
staging_dir="$work_dir/KinetraMuJoCo"
mounted=false

cleanup() {
  if [[ "$mounted" == true ]]; then
    hdiutil detach "$mount_dir" >/dev/null 2>&1 || true
  fi
  rm -rf "$work_dir"
}
trap cleanup EXIT

verify_hash() {
  local expected=$1
  local path=$2
  local actual
  actual=$(shasum -a 256 "$path" | awk '{print $1}')
  if [[ "$actual" != "$expected" ]]; then
    echo "SHA-256 mismatch for $path: $actual" >&2
    exit 68
  fi
}

verify_hash "$DMG_SHA256" "$dmg_path"
verify_hash "$FIXTURE_SHA256" "$crate_dir/resources/differential_drive.xml"
mkdir -p "$mount_dir" "$target_dir" "$link_dir" "$staging_dir/bin" \
  "$staging_dir/Frameworks" "$staging_dir/licenses"
hdiutil attach -readonly -nobrowse -mountpoint "$mount_dir" "$dmg_path" >/dev/null
mounted=true

framework="$mount_dir/mujoco.framework"
dylib="$framework/Versions/A/libmujoco.3.12.0.dylib"
license="$mount_dir/LICENSE"
notices="$mount_dir/THIRD_PARTY_NOTICES"
for required in "$framework" "$dylib" "$license" "$notices"; do
  if [[ ! -e "$required" ]]; then
    echo "official distribution is missing $required" >&2
    exit 69
  fi
done

verify_hash "$FRAMEWORK_SHA256" "$dylib"
verify_hash "$LICENSE_SHA256" "$license"
verify_hash "$NOTICES_SHA256" "$notices"
architectures=$(lipo -archs "$dylib")
if [[ "$architectures" != "x86_64 arm64" && "$architectures" != "arm64 x86_64" ]]; then
  echo "unexpected framework architectures: $architectures" >&2
  exit 70
fi
if [[ "$(otool -D "$dylib" | sed -n '2p')" != "$INSTALL_NAME" ]]; then
  echo "unexpected framework install name" >&2
  exit 71
fi
codesign --verify --deep --strict --verbose=2 "$framework"
signature=$(codesign -dv --verbose=4 "$framework" 2>&1)
if ! rg -q "^TeamIdentifier=$TEAM_IDENTIFIER$" <<<"$signature"; then
  echo "unexpected framework signing team" >&2
  exit 72
fi
if ! rg -q '^CodeDirectory .* flags=.*runtime' <<<"$signature"; then
  echo "framework is missing hardened-runtime signature flags" >&2
  exit 73
fi

ln -s "$dylib" "$link_dir/libmujoco.dylib"
export CARGO_TARGET_DIR="$target_dir"
export MUJOCO_DYNAMIC_LINK_DIR="$link_dir"

cargo +1.95.0 fmt --manifest-path "$crate_dir/Cargo.toml" -- --check
cargo +1.95.0 check --manifest-path "$crate_dir/Cargo.toml" --all-targets --locked
cargo +1.95.0 clippy --manifest-path "$crate_dir/Cargo.toml" --all-targets --locked -- -D warnings
python3 "$repo_dir/tools/check_native_advisory_exception.py"
cargo deny --offline --config "$crate_dir/deny.toml" \
  --manifest-path "$crate_dir/Cargo.toml" check

mkdir -p "$target_dir/debug/Frameworks" "$target_dir/Frameworks"
cp -R "$framework" "$target_dir/debug/Frameworks/mujoco.framework"
cp -R "$framework" "$target_dir/Frameworks/mujoco.framework"
cargo +1.95.0 test --manifest-path "$crate_dir/Cargo.toml" --all-targets --locked
for repetition in 1 2 3; do
  cargo +1.95.0 test --manifest-path "$crate_dir/Cargo.toml" --locked \
    --test native_worker supervised_native_worker_reaches_a_verified_receipt_and_reaps_cleanly
done
cargo +1.95.0 test --manifest-path "$crate_dir/Cargo.toml" --locked \
  --features qualification-fault-injection --test native_worker
cargo +1.95.0 build --manifest-path "$crate_dir/Cargo.toml" --release --locked

cp "$target_dir/release/kinetra-mujoco-worker" "$staging_dir/bin/kinetra-mujoco-worker"
cp -R "$framework" "$staging_dir/Frameworks/mujoco.framework"
cp "$license" "$staging_dir/licenses/LICENSE-MUJOCO"
cp "$notices" "$staging_dir/licenses/THIRD_PARTY_NOTICES-MUJOCO"

worker="$staging_dir/bin/kinetra-mujoco-worker"
dependencies=$(otool -L "$worker" | sed -n '2,$s/^[[:space:]]*\([^[:space:]]*\).*/\1/p')
if [[ "$(rg -x -c "$INSTALL_NAME" <<<"$dependencies")" -ne 1 ]]; then
  echo "worker does not have exactly one qualified MuJoCo dependency" >&2
  exit 74
fi
rpaths=$(otool -l "$worker" | awk '/cmd LC_RPATH/{getline; getline; print $2}')
if [[ "$rpaths" != "@executable_path/../Frameworks" ]]; then
  echo "worker rpath set is not the single fixed application-relative path" >&2
  exit 75
fi
if rg -v \
  "^($INSTALL_NAME|/usr/lib/libSystem\\.B\\.dylib|/usr/lib/libiconv\\.2\\.dylib)$" \
  <<<"$dependencies"; then
  echo "worker has an unexpected direct dynamic dependency" >&2
  exit 76
fi
if env | rg -q '^DYLD_(LIBRARY|FRAMEWORK)_PATH='; then
  echo "qualification refuses an inherited DYLD loader-path override" >&2
  exit 77
fi

worker_sha=$(shasum -a 256 "$worker" | awk '{print $1}')
lock_sha=$(shasum -a 256 "$crate_dir/Cargo.lock" | awk '{print $1}')
mv "$staging_dir" "$output_path"

echo "qualified_bundle=$output_path"
echo "worker_sha256=$worker_sha"
echo "fixture_sha256=$FIXTURE_SHA256"
echo "native_lock_sha256=$lock_sha"
echo "mujoco_framework_sha256=$FRAMEWORK_SHA256"
