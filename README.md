# Desktop Migu · GNOME Wayland 포크

[mercen-lee/desktop-migu](https://github.com/mercen-lee/desktop-migu)를 포크한 GNOME Wayland용 버전입니다.

**작은 창 안이 아니라 바탕화면 전체가 밐빵이의 놀이터입니다.** 원본은 GNOME Wayland에서 정해진 창 안에서만 놀지만, 여기서는 바탕화면을 돌아다니고, 열어 둔 창 위에 앉고, 다른 모니터로도 데려갈 수 있습니다. 여러 마리를 함께 불러도 됩니다.

캐릭터와 앱은 모두 원작자의 작업이며, 원본 README는 [아래](#desktop-migu)에 영어로 있습니다. [한국어판](README.ko.md)도 있습니다.

| 창 위에 앉기 | 커서에 매달려 그네 타기 |
| :---: | :---: |
| <img src="docs/images/sit.webp" alt="GNOME 텍스트 편집기 창 위에 앉아 있는 밐빵이" width="400"> | <img src="docs/images/swing.webp" alt="마우스 커서에 매달려 웃고 있는 밐빵이" width="400"> |

<img src="docs/images/together.webp" alt="GNOME 텍스트 편집기 창 위에 함께 있는 밐빵이 세 마리. 하나는 앉아 있고 둘은 마주 보고 있음" width="810">

## 원본과 다른 점

- **바탕화면 전체에서 놀기**: 작은 셸 확장이 커서와 창의 위치를 알려 주어 GNOME Wayland에서도 창 밖으로 나옵니다. 원본은 KDE Plasma, Hyprland, niri 같은 다른 Wayland 환경의 바탕화면은 지원하지만 GNOME에서는 창 모드로 열립니다.
- **상단 막대 메뉴**: 트레이 아이콘을 보여 주는 확장이 없으면 크기, 소리, 홈페이지, 부르기와 돌려보내기, 종료 메뉴가 상단 막대에 나타납니다.

  <img src="docs/images/menu.webp" alt="상단 막대의 밐빵이 아이콘을 눌러 연 메뉴. 크기, 효과음, 공식 홈페이지, 한 마리 더 부르기, 한 마리 돌려보내기, 밐빵이 종료가 있음" width="300">

- **확장으로 켜고 끄기**: 확장을 켜면 밐빵이가 나타나고 끄면 사라집니다. 로그인할 때도 함께 시작하므로 원본의 자동 실행 메뉴는 보이지 않습니다. 앱이 없으면 설치 방법을 알려 줍니다.
- **여러 마리 부르기**: 메뉴의 **한 마리 더 부르기**로 늘리고 **한 마리 돌려보내기**로 줄입니다. 앱을 한 번 더 열어도 늘어납니다. 마리마다 CPU 코어 하나의 4분의 1 정도를 더 씁니다. 확장을 껐다 켜면 한 마리로 돌아옵니다.
- **업데이트 안내 없음**: 원본의 새 버전에는 이 확장 지원이 없으므로, 확장을 쓰는 동안에는 업데이트를 확인하지 않습니다. 업데이트는 아래 방법으로 직접 합니다.
- **소리 출력**: Linux에서는 PipeWire나 PulseAudio를 먼저 사용해 시스템에서 고른 출력 장치로 소리가 납니다. Arch Linux처럼 PipeWire의 ALSA 장치가 기본으로 들어 있으면 `pipewire-alsa`가 없어도 됩니다.

## GNOME에서 실행하기

이 포크는 빌드된 파일을 배포하지 않습니다. 아래 원본 README의 다운로드 파일에는 이 변경이 들어 있지 않으니 소스에서 빌드하세요. [Rust 1.95 이상과 Cargo](https://rustup.rs/), ALSA, X11, Wayland, xkbcommon 개발 라이브러리, Xwayland가 필요합니다.

1. 저장소를 받아 앱과 확장을 설치합니다. 현재 사용자에게만 설치하며 관리자 권한은 필요하지 않습니다.

   ```sh
   git clone https://github.com/warwickpark/desktop-migu-gnome.git
   cd desktop-migu-gnome
   tools/install-linux.sh
   tools/install-gnome.sh
   ```

2. 로그아웃했다가 다시 로그인합니다.
3. 밐빵이가 나타납니다. 메뉴에서 종료했다면 앱 목록에서 **Desktop Migu**를 열거나 확장을 껐다 켜세요. 튜토리얼은 앱 아이콘을 오른쪽 클릭하면 다시 볼 수 있습니다.

업데이트하려면 저장소를 새로 받은 뒤 두 설치 스크립트를 다시 실행하고, 확장이 바뀌었다면 재로그인하세요. 앱은 `tools/uninstall-linux.sh`로, 확장은 `gnome-extensions uninstall migu@mercen.net`으로 지웁니다.

### 확장 패키지로 설치하기

`tools/package-gnome.sh`는 커밋하고 푸시한 상태에서 `dist/migu@mercen.net.shell-extension.zip`을 만듭니다. 이 파일만 있으면 저장소 없이 설치할 수 있습니다.

1. `gnome-extensions install migu@mercen.net.shell-extension.zip`을 실행하고 재로그인한 뒤 확장을 켭니다.
2. 앱이 없다는 알림에서 **터미널에서 설치**를 누릅니다. 확장과 같은 버전의 소스를 받아 빌드하며, 끝나면 밐빵이가 나타납니다. 빌드에 필요한 도구가 없으면 Fedora, Ubuntu, Arch Linux에서는 물어본 뒤 설치하며, 이때만 관리자 암호가 필요합니다. 다른 배포판에서는 무엇이 필요한지 알려 줍니다.

   <img src="docs/images/notice.webp" alt="밐빵이 앱을 설치해 달라는 GNOME 알림과 터미널에서 설치, 명령 복사 버튼" width="450">

확장을 업데이트한 뒤 앱도 맞추려면 `sh ~/.local/share/gnome-shell/extensions/migu@mercen.net/install.sh`를 실행하세요. 받은 소스는 `~/.cache/desktop-migu`에 남으며 지워도 됩니다.

### 고친 코드 실행하기

확장은 설치된 앱에만 답하므로 `cargo run`으로 실행하면 창 모드로 열립니다. 고친 코드를 바탕화면에서 보려면 밐빵이를 종료하고 `tools/install-linux.sh`로 설치한 뒤 다시 여세요. 그래도 창 모드로 열리면 `gnome-extensions info migu@mercen.net`으로 확장이 켜져 있는지 확인하세요.

## 알아둘 점

- GNOME 51.2에서 확인했습니다. 확장은 GNOME 46\~51에 설치할 수 있지만, 현재 버전을 46\~50에서 확인하지는 않았습니다.
- 화면 배율 100%를 기준으로 만들었습니다. 다른 배율에서는 위치가 어긋날 수 있습니다.
- 한 번에 모니터 하나에서만 놀고, 전체 화면 앱이 켜져 있는 동안에는 숨습니다. 앱을 켜면 주 모니터에서 시작합니다. 혼자 걸어서 다른 모니터로 가거나, 다른 모니터에서 부를 때 오지는 않습니다.
- 확장은 설치된 밐빵이에게만 커서와 창의 위치를 알려 줍니다. 창 제목과 앱 이름은 내보내지 않습니다. 같은 사용자로 실행되는 다른 프로그램을 완전히 막는 보안 장치는 아닙니다.
- GNOME이 아닌 환경에서는 원본과 똑같이 동작합니다. 확장은 필요하지 않습니다.

---

# Desktop Migu

**English** · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

<img align="right" src="web/public/images/still.png" alt="Migu sitting down" width="160">

Meet **Migu**, a 3D desktop pet who swings from your cursor and perches on the edges of your windows. Desktop Migu is an unofficial Hatsune Miku fan project built with Rust and wgpu.

Shake your cursor from side to side two or three times. When Migu runs over and grabs it with both hands, give her a gentle swing. If you swing too hard and she starts to sulk, try patting her head.

## Get started

Download the [Mac ZIP for Apple silicon](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-macOS-arm64.zip) or the [Windows x64 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Windows-x64.zip). Unzip it and open `Desktop Migu.app` or `Desktop Migu.exe`.

On Linux x64, look for `Desktop-Migu-Linux-x64.tar.gz` on the [latest release page](https://github.com/mercen-lee/desktop-migu/releases/latest). Extract it and run `./migu` from the extracted directory. If the archive is missing, [build from source](#build-from-source). The [Fedora guide](#running-on-fedora) covers dependencies and desktop support.

The tutorial opens on your first launch. Pick Migu up at the end to bring her onto your desktop.

### Updates

Click the Migu icon in the menu bar or system tray to see your current version. The app checks [GitHub Releases](https://github.com/mercen-lee/desktop-migu/releases/latest) for the latest stable release at launch and every 12 hours after that. If the check fails, it retries in an hour. You can also check again from the menu.

When a new version appears, choose **Update to vX.Y.Z and Restart**. The app downloads the archive only when you click. It checks the file size, SHA-256 digest and publisher’s signature before replacing the app. Your settings carry over. If verification fails, the current app keeps running.

The menu offers **Open Download Page** if the installed app lacks the publisher’s public key, the release lacks a matching archive or signature, or the app cannot write to its installation folder. This also applies if your system lacks OpenSSH’s `ssh-keygen -Y verify` command. On Linux, the updater uses `curl`, `tar`, `sha256sum` and `ssh-keygen`.

## Playing with Migu

| What you want to do | How to do it |
| --- | --- |
| Invite a friend | Launch the app again for each extra Migu. When two rest near each other on the same screen, they sometimes wave to each other. |
| Send one home | **Send One Home** appears in the tray when you have at least two. The last one to arrive goes home first. **Quit Migu** sends everyone home. |
| Give her a swing | Shake the cursor to call her, then move it gently from side to side once she grabs on. Click to let her drop. |
| Move to another monitor | Pick her up and drag her across. She can also cross screens while hanging from your cursor. |
| Sit on a window | Let go when her feet are just above the top edge. She moves with the window. |
| Change her size | Choose 50%, 100%, 150% or 200% under **Settings → Size** in the menu bar or tray. |
| Start at login | Turn on **Settings → Start on login**. Turn it off to stop launching at your next login. |
| Cheer her up | Move the cursor back and forth in short strokes over her head. |
| Mute or quit | Turn off **Settings → Sound effects** or choose **Quit Migu**. |

On macOS, Windows and X11, Migu starts on the monitor you last carried her to, or on your primary monitor if that one is disconnected. If you disconnect her monitor, she moves to a remaining screen. On Wayland, the compositor chooses the display.

All the Migus share a single tray icon, size and sound settings. Quit and reopen the app to start with one Migu at your last chosen size. The tutorial uses the default size so the instructions stay visible. In windowed mode, press `S` to cycle through the four sizes.

**Start on login** is off by default and applies to your account only. On Linux it controls the same XDG autostart entry as the installer’s `--autostart` option. If you added a startup command directly to your compositor configuration, remove it there.

In desktop mode, Migu reads the cursor position, window positions and stacking order. She never captures window contents or saves window titles. Movement and audio playback run locally.

## Build from source

Install [Rust and Cargo](https://rustup.rs/), then run the following command from the repository root. The executable includes the model and all 154 voice clips.

```sh
cargo run --release --locked
```

Append `-- --windowed` to keep Migu in a window or `-- --tutorial` to replay the tutorial. Run the tests with `cargo test --release --locked`.

| Platform | Requirements |
| --- | --- |
| macOS | The packaging script builds for your Mac’s architecture. The website offers a build for Apple silicon. |
| Windows | Desktop mode requires DirectX 12. |
| Linux | Install the ALSA and Wayland/X11 development libraries. See the Fedora instructions below. |

### Running on Fedora

To build on Fedora, install Rust 1.90 or later with [rustup](https://rustup.rs/) and install these packages.

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel wayland-devel \
  libxkbcommon-devel libX11-devel
sudo dnf install mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

Build and install for your user account from the repository root.

```sh
cargo build --release --locked
tools/install-linux.sh --skip-build
```

If you’re using a release archive, install the runtime libraries first.

```sh
sudo dnf install libwayland-client libwayland-cursor libwayland-egl \
  libxkbcommon libX11 alsa-lib mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

`tools/install-linux.sh` puts the executable in `~/.local/bin/migu` and the `.desktop` file and icons under `~/.local/share`. Pass `--autostart` to start Migu when you log in. If you run niri on its own, you can also add `spawn-at-startup "migu"` to `~/.config/niri/config.kdl`. On Hyprland, use `exec-once = migu` in `hyprland.conf`. Archives built with `tools/package-linux.sh` include `./install.sh`, which accepts the same options.

#### Calling Migu on Wayland

On compositors such as niri that don’t expose global cursor coordinates, Migu detects shakes from relative mouse or touchpad movement. She estimates the cursor position outside her own window, so it can drift. Clicks and pats use only the input Wayland delivers over Migu.

- Run `migu --check-input` to see which pointing devices are available. You can still interact directly with Migu without extra permissions.
- The installer’s optional `--input-access` flag uses administrator privileges to install `/etc/udev/rules.d/70-migu-mouse.rules`. The rule covers mice, pointing sticks and touchpads that aren’t classified as keyboards. The app also excludes composite devices with keyboard keys.
- **Device permissions matter.** systemd’s `uaccess` grants the active user read and write access to those devices. Migu opens them read-only, but other programs running under the same account can use those permissions too.
- To remove the rule, quit Migu and run the installer with `--remove-input-access`. If access persists, reconnect the device or restart your system, then check again with `migu --check-input`.

Linux desktop features depend on your compositor.

| Session | Desktop support |
| --- | --- |
| niri | Migu uses a wlr-layer-shell overlay and reads window positions and open/close events through niri IPC. With access to a pointing device, she responds to cursor shakes over an empty desktop. |
| Hyprland | Full desktop support. Migu uses wlr-layer-shell and Hyprland IPC to track windows, global cursor coordinates and full-screen state. |
| KDE Plasma 6 on Wayland | Full desktop support, including standing on panels. A KWin script reads window positions and global cursor coordinates while Migu is running. |
| X11 | Requires a compositor and an EWMH-compatible window manager. |
| Other Wayland sessions | With wlr-layer-shell, Migu plays on the floor and stays clear of space reserved for panels. She can respond to shakes over an empty desktop with pointing device access, but cannot read window positions or global cursor coordinates. Without wlr-layer-shell, she opens in a window. |

On X11, transparent windows can disappear with Mesa’s software Vulkan driver (lavapipe) before version 24.0.2. The app switches to OpenGL automatically in that case. Fedora users need `mesa-libEGL` and `mesa-dri-drivers` for this fallback.

The tray icon appears in panels and shells that support StatusNotifierItem over D-Bus, including Noctalia and Waybar. Migu keeps running even without a tray.

### Web demo

The site uses Astro and WebAssembly. Install Node.js 24 and Rust, then run these commands from the repository root.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.122 --locked
npm --prefix web ci
npm --prefix web run dev
```

Open the [local site](http://localhost:4321/). Edit [the translations](web/words.json) for the four language versions. Run `tools/web.sh` to build the site in `dist/site/`. The website uses Google Tag Manager.

## Releases and deployment

- Push a tag such as `v1.2.3` to run the [release workflow](.github/workflows/release.yml). It builds macOS arm64, Windows x64 and Linux x64 archives using the version in the tag and publishes them to GitHub Releases. If you publish a stable release in GitHub’s UI, the workflow adds missing files and leaves existing ones in place.
- The website links to the release GitHub marks as latest. Keep archive names consistent with the [download links](web/src/site.js).
- The [website workflow](.github/workflows/web.yml) runs after a release or when site or demo changes reach `main`. It deploys the latest `main` to Vercel once the latest stable release includes both ZIP files and the Linux tar.gz archive.

For the initial setup, set the Vercel project root to the repository root and connect `migu.mercen.net`. Add `VERCEL_TOKEN`, `VERCEL_ORG_ID` and `VERCEL_PROJECT_ID` as secrets in the GitHub `Release` environment. The [Vercel configuration](vercel.json) disables automatic Git deployments to avoid duplicate builds.

### Signing updates

1. Create a dedicated OpenSSH Ed25519 key pair. Set the GitHub Actions repository variable `MIGU_UPDATE_PUBLIC_KEY` to the single public key line (`ssh-ed25519 …`). The build embeds this key in the app.
2. Restrict the `UpdateSigning` environment to release tags and designate a reviewer. Store the private key in the environment secret `MIGU_UPDATE_SIGNING_KEY`. Use a dedicated key without a passphrase for unattended signing. Keep the private key out of the repository.
3. When the build is ready, check the tag and commit in GitHub Actions. Click [**Review deployments**](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/review-deployments), select `UpdateSigning` and click **Approve and deploy**. A separate job signs each archive using its version and file name. For example, the macOS archive for `v1.2.3` uses `desktop-migu/v1.2.3/Desktop-Migu-macOS-arm64.zip`. The workflow publishes each archive with its `.sig` file.

Users must install the first version containing the trusted public key manually. Builds without the key offer manual downloads only. If you change the signing key, apps that trust the old key cannot install updates signed by the new one.

## Credits and licensing

Design by **Yomene** · [X](https://x.com/vocaloid_x39) · [Instagram](https://www.instagram.com/yomene_39/)

3D model by **BlueCu** · [X](https://x.com/B1ue_save)

Hatsune Miku © Crypton Future Media, INC. 2007 · [Piapro Character License](https://piapro.jp/license/pcl/summary)

The [MIT License](LICENSE) covers the source code only. See [credits and usage terms](CREDITS.md) for the assets.
