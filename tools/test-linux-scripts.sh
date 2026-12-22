#!/bin/sh
# Exercise the Linux installer and packager without compiling or touching a
# user's XDG directories. Run with sh tools/test-linux-scripts.sh.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
temp=$(mktemp -d "${TMPDIR:-/tmp}/migu-linux-scripts.XXXXXX")
trap 'rm -rf "$temp"' EXIT

export HOME="$temp/home"
project="$temp/project"
mkdir -p "$HOME" "$project/tools" "$project/packaging/linux" "$project/assets/icons" \
  "$project/assets/fonts" "$project/target/release" "$project/bin"
cp "$root/tools/package-linux.sh" "$root/tools/install-linux.sh" \
  "$root/tools/release-env.sh" "$project/tools/"
cp "$root/packaging/linux/install.sh" "$root/packaging/linux/net.mercen.migu.desktop" \
  "$root/packaging/linux/70-migu-mouse.rules" "$project/packaging/linux/"
printf '#!/bin/sh\nexit 0\n' > "$project/target/release/migu"
printf 'icon\n' > "$project/assets/icons/icon-256.png"
printf 'icon\n' > "$project/assets/icons/icon-512.png"
printf 'font licence\n' > "$project/assets/fonts/MiguRound-LICENSE.txt"
printf 'licence\n' > "$project/LICENSE"
printf 'credits\n' > "$project/CREDITS.md"
printf '#!/bin/sh\nexit 0\n' > "$project/bin/cargo"
printf '#!/bin/sh\necho x86_64\n' > "$project/bin/uname"
chmod +x "$project/bin/cargo" "$project/bin/uname"

export PATH="$project/bin:$PATH" MIGU_VERSION=0.1.0 CARGO_TARGET_DIR="$project/target"
cd "$project"
mkdir -p "$project/dist/Desktop-Migu-Linux-x64"
printf 'old package file\n' > "$project/dist/Desktop-Migu-Linux-x64/stale.txt"
tools/package-linux.sh
tar -tzf "$project/dist/Desktop-Migu-Linux-x64.tar.gz" > "$temp/archive-files"
grep -Fx 'Desktop-Migu-Linux-x64/migu' "$temp/archive-files" >/dev/null
grep -Fx 'Desktop-Migu-Linux-x64/70-migu-mouse.rules' "$temp/archive-files" >/dev/null
grep -Fx 'SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_MOUSE}=="1", ENV{ID_INPUT_KEYBOARD}!="1", TAG+="uaccess"' "$project/packaging/linux/70-migu-mouse.rules" >/dev/null
grep -Fx 'SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_POINTINGSTICK}=="1", ENV{ID_INPUT_KEYBOARD}!="1", TAG+="uaccess"' "$project/packaging/linux/70-migu-mouse.rules" >/dev/null
grep -Fx 'SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_TOUCHPAD}=="1", ENV{ID_INPUT_KEYBOARD}!="1", TAG+="uaccess"' "$project/packaging/linux/70-migu-mouse.rules" >/dev/null
if grep -Fqx 'Desktop-Migu-Linux-x64/stale.txt' "$temp/archive-files"; then
  echo 'stale file entered Linux archive' >&2
  exit 1
fi
rm -rf "$project/dist"
tools/package-linux.sh
test -s "$project/dist/Desktop-Migu-Linux-x64.tar.gz"

dollar='$'
quote='"'
backslash='\'
data="$temp/Data % dollar${dollar} quote${quote} slash${backslash}"
bindir="$data/bin"
datadir="$data/data"
config="$data/config"
expected_exec="Exec=\"$temp/Data %% dollar\\\\${dollar} quote\\\\${quote} slash\\\\\\\\/bin/migu\""
expected_try_exec="TryExec=$temp/Data % dollar${dollar} quote${quote} slash\\\\/bin/migu"
export XDG_BIN_HOME="$bindir" XDG_DATA_HOME="$datadir" XDG_CONFIG_HOME="$config"
tools/install-linux.sh --skip-build
desktop="$datadir/applications/net.mercen.migu.desktop"
grep -Fx "$expected_exec" "$desktop" >/dev/null
grep -Fx "$expected_try_exec" "$desktop" >/dev/null
test ! -e "$config/autostart/net.mercen.migu.desktop"
mkdir "$temp/unpacked"
tar -C "$temp/unpacked" -xzf "$project/dist/Desktop-Migu-Linux-x64.tar.gz"
"$temp/unpacked/Desktop-Migu-Linux-x64/install.sh" --autostart
grep -Fx "$expected_exec" "$desktop" >/dev/null
grep -Fx "$expected_try_exec" "$desktop" >/dev/null
cmp "$desktop" "$config/autostart/net.mercen.migu.desktop"

# Exercise both permission paths without modifying any system files, even as root.
export PRIVILEGED_LOG="$temp/privileged"
printf '#!/bin/sh\necho 1000\n' > "$project/bin/id"
printf '#!/bin/sh\nexit 1\n' > "$project/bin/udevadm"
cat > "$project/bin/sudo" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$PRIVILEGED_LOG"
EOF
chmod +x "$project/bin/id" "$project/bin/udevadm" "$project/bin/sudo"
tools/install-linux.sh --skip-build --input-access > "$temp/install-access"
grep -Ex 'install -D -m 644 .*/packaging/linux/70-migu-mouse[.]rules /etc/udev/rules[.]d/70-migu-mouse[.]rules' "$PRIVILEGED_LOG" >/dev/null
tools/install-linux.sh --remove-input-access > "$temp/remove-access"
grep -Fx 'rm -f /etc/udev/rules.d/70-migu-mouse.rules' "$PRIVILEGED_LOG" >/dev/null
test "$(grep -Fxc 'udevadm control --reload-rules' "$PRIVILEGED_LOG")" -eq 2
test "$(grep -Fxc 'udevadm trigger --subsystem-match=input --action=change' "$PRIVILEGED_LOG")" -eq 2

tools/install-linux.sh --help > "$temp/install-help"
grep -F -- '--remove-input-access removes Migu' "$temp/install-help" >/dev/null
if tools/install-linux.sh --skip-build --input-access --remove-input-access 2>/dev/null; then
  echo 'conflicting input access options unexpectedly succeeded' >&2
  exit 1
fi

newline='
'
carriage_return=$(printf '\r')
for separator in "$newline" "$carriage_return" '='; do
  bad_data="$temp/bad${separator}path"
  if XDG_BIN_HOME="$bad_data/bin" tools/install-linux.sh --skip-build 2>/dev/null; then
    echo 'invalid executable path unexpectedly produced a desktop entry' >&2
    exit 1
  fi
  test ! -e "$bad_data"
done

printf '%s\n' 'Linux script tests passed'
