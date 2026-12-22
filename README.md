# Desktop Migu · GNOME Wayland 포크

[mercen-lee/desktop-migu](https://github.com/mercen-lee/desktop-migu)를 포크한 GNOME Wayland용 버전입니다.

**작은 창 안이 아니라 바탕화면 전체가 밐빵이의 놀이터입니다.** 원본은 GNOME Wayland에서 정해진 창 안에서만 놀지만, 여기서는 바탕화면을 돌아다니고, 열어 둔 창 위에 앉고, 다른 모니터로도 데려갈 수 있습니다. 대신 밐빵이는 한 번에 한 마리만 나옵니다.

캐릭터와 앱은 모두 원작자의 작업이며, 원본 README는 [아래](#desktop-migu)에 있습니다.

| 창 위에 앉기 | 커서에 매달려 그네 타기 |
| :---: | :---: |
| <img src="docs/images/sit.webp" alt="GNOME 텍스트 편집기 창 위에 앉아 있는 밐빵이" width="400"> | <img src="docs/images/swing.webp" alt="마우스 커서에 매달려 웃고 있는 밐빵이" width="400"> |

## 원본과 다른 점

- **바탕화면 전체에서 놀기**: 작은 셸 확장이 커서와 창의 위치를 알려 주어 GNOME Wayland에서도 창 밖으로 나옵니다. 원본은 KDE Plasma, Hyprland, niri 같은 다른 Wayland 환경의 바탕화면은 지원하지만 GNOME에서는 창 모드로 열립니다.
- **상단 막대 메뉴**: 트레이 아이콘을 보여 주는 확장이 없으면 크기, 소리, 홈페이지, 종료 메뉴가 상단 막대에 나타납니다.

  <img src="docs/images/menu.webp" alt="상단 막대의 밐빵이 아이콘을 눌러 연 메뉴. 설정 안에 크기와 효과음이 있음" width="300">

- **확장으로 켜고 끄기**: 확장을 켜면 밐빵이가 나타나고 끄면 사라집니다. 로그인할 때도 함께 시작하므로 원본의 자동 실행 메뉴는 보이지 않습니다. 앱이 없으면 설치 방법을 알려 줍니다.
- **한 마리만**: Linux에서는 앱을 여러 번 열어도 한 마리만 나옵니다. 원본은 여러 번 열면 그만큼 나옵니다.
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

### 설치하지 않고 실행하기

설치하지 않고 실행하려면 `tools/install-gnome.sh`로 확장만 설치하고 재로그인한 뒤 `cargo run --release --locked`를 쓰세요. 창 모드로 열리면 `gnome-extensions info migu@mercen.net`으로 확장이 켜져 있는지 확인하세요.

## 알아둘 점

- GNOME 51.2에서 확인했습니다. 확장은 GNOME 46\~51에 설치할 수 있지만, 현재 버전을 46\~50에서 확인하지는 않았습니다.
- 화면 배율 100%를 기준으로 만들었습니다. 다른 배율에서는 위치가 어긋날 수 있습니다.
- 한 번에 모니터 하나에서만 놀고, 전체 화면 앱이 켜져 있는 동안에는 숨습니다. 앱을 켜면 주 모니터에서 시작합니다. 혼자 걸어서 다른 모니터로 가거나, 다른 모니터에서 부를 때 오지는 않습니다.
- 확장이 켜져 있는 동안에는 같은 세션의 다른 앱도 D-Bus로 커서와 창의 위치를 읽을 수 있습니다. 창 제목과 앱 이름은 내보내지 않습니다.
- GNOME이 아닌 환경에서는 원본과 똑같이 동작합니다. 확장은 필요하지 않습니다.

---

# Desktop Migu

<img align="right" src="web/public/images/still.png" alt="앉아 있는 밐빵이" width="160">

커서에 매달려 그네를 타고 창 위에 걸터앉는 3D 데스크톱 펫, **밐빵이**입니다.
Rust와 wgpu로 만든 하츠네 미쿠 비공식 팬 프로젝트입니다.

커서를 좌우로 두세 번 흔들어 보세요. 밐빵이가 달려와 두 손으로 커서를 잡으면 천천히 그네를 태워 주세요. 너무 세게 흔들어서 토라졌다면 머리를 살살 쓰다듬어 주세요.

## 실행하기

[Mac용 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-macOS-arm64.zip) 또는 [Windows용 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Windows-x64.zip)을 받아 압축을 풀고 `Desktop Migu.app` 또는 `Desktop Migu.exe`를 여세요.

Linux x64에서는 [tar.gz 파일](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Linux-x64.tar.gz)의 압축을 풀고 폴더 안에서 `./migu`를 실행하세요. [Linux 설치 안내](#linuxfedora에서-실행하기)에서 필요한 라이브러리와 데스크톱별 지원 범위를 확인할 수 있습니다.

처음에는 튜토리얼 창이 열립니다. 마지막에 밐빵이를 들어 올리면 바탕화면으로 데려올 수 있어요.

### 소스에서 빌드하기

[Rust와 Cargo](https://rustup.rs/)를 설치한 뒤 프로젝트 루트에서 실행하세요. 모델과 음성 154개가 실행 파일에 포함됩니다.

```sh
cargo run --release --locked
```

| 환경 | 실행 조건 |
| --- | --- |
| macOS | 배포 스크립트는 현재 Mac의 아키텍처로 빌드합니다. 웹사이트에서 제공하는 빌드는 Apple Silicon용입니다. |
| Windows | 데스크톱 모드에는 DirectX 12가 필요합니다. |
| Linux | ALSA와 Wayland/X11 개발 라이브러리가 필요합니다. 아래 Fedora 설치 안내를 참고하세요. |

### Linux(Fedora)에서 실행하기

Fedora에서는 Rust 1.90 이상(예: [rustup](https://rustup.rs/))과 다음 패키지를 먼저 설치하세요.

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel wayland-devel \
  libxkbcommon-devel libX11-devel
sudo dnf install mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

그다음 저장소 루트에서 빌드하고 현재 사용자 계정에 설치합니다.

```sh
cargo build --release --locked
tools/install-linux.sh --skip-build
```

릴리스 압축 파일로 설치할 때는 실행 라이브러리를 먼저 설치하세요.

```sh
sudo dnf install libwayland-client libwayland-cursor libwayland-egl \
  libxkbcommon libX11 alsa-lib mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

`tools/install-linux.sh`는 실행 파일을 `~/.local/bin/migu`에, `.desktop` 파일과 아이콘을 `~/.local/share`에 설치합니다. 자동 실행은 `--autostart`로 설정하세요. niri를 단독으로 실행한다면 `~/.config/niri/config.kdl`에 `spawn-at-startup "migu"`를, Hyprland에서는 `hyprland.conf`에 `exec-once = migu`를 추가해도 됩니다. `tools/package-linux.sh`로 만든 압축 파일에서는 `./install.sh`에 같은 옵션을 사용할 수 있습니다.

#### Wayland에서 커서를 흔들어 부르기

niri처럼 전역 커서 위치를 알려 주지 않는 환경에서는 마우스나 터치패드의 상대 이동으로 흔들기를 인식합니다. 밐빵이 밖에서의 커서 위치는 추정값이므로 실제 위치와 차이가 날 수 있습니다. 클릭과 쓰다듬기는 Wayland가 밐빵이 위에서 전달한 입력으로만 처리합니다.

- `migu --check-input`으로 사용 가능한 포인터 장치를 확인하세요. 접근 권한 없이도 밐빵이 위에서 마우스를 사용할 수 있습니다.
- `--input-access`는 선택 사항입니다. 관리자 권한으로 `/etc/udev/rules.d/70-migu-mouse.rules`를 설치합니다. 이 규칙은 키보드로 분류되지 않은 마우스, 포인팅 스틱과 터치패드에 적용됩니다. 앱도 키보드 키가 있는 복합 장치를 제외합니다.
- **권한 범위**에 주의하세요. systemd의 `uaccess`는 활성 사용자 계정에 해당 장치의 읽기·쓰기 권한을 줍니다. 밐빵이는 읽기 전용으로 열지만 같은 사용자로 실행되는 다른 프로그램도 이 권한을 사용할 수 있습니다.
- 규칙을 제거하려면 밐빵이를 종료하고 설치 프로그램에 `--remove-input-access`를 붙여 실행하세요. 기존 권한이 남아 있다면 장치를 다시 연결하거나 시스템을 재시작한 뒤 `migu --check-input`으로 확인하세요.

Linux 데스크톱 모드는 컴포지터마다 지원 범위가 다릅니다.

| 세션 | 데스크톱 모드 |
| --- | --- |
| niri | wlr-layer-shell 오버레이로 동작합니다. 창 위치와 여닫힘은 niri IPC로 읽습니다. 포인터 장치를 읽을 수 있으면 빈 바탕화면에서도 커서를 흔들어 부를 수 있습니다. |
| Hyprland | wlr-layer-shell 오버레이와 Hyprland IPC로 창 위치, 전역 커서 위치, 전체 화면을 읽습니다. 데스크톱 모드 전체 기능이 동작합니다. |
| KDE Plasma 6 (Wayland) | 창 위치와 전역 커서를 KWin 스크립트로 읽습니다. 스크립트는 밐빵이가 켜져 있는 동안에만 동작합니다. 패널 위에 서며, 데스크톱 모드 전체 기능이 동작합니다. |
| X11 | 컴포지터와 EWMH 창 관리자가 있는 X11에서 동작합니다. |
| 기타 Wayland | wlr-layer-shell을 지원하면 패널이 예약한 공간을 제외한 바탕화면에서 동작합니다. 포인터 장치 읽기 권한이 있으면 빈 바탕화면에서도 커서 흔들기로 부를 수 있고, 창 위치와 전역 커서는 읽지 못해 바닥에서만 놉니다. wlr-layer-shell이 없으면 창 모드로 열립니다. |

X11에서 Mesa 24.0.2 미만의 소프트웨어 Vulkan 드라이버(lavapipe)를 쓰면 투명 창이 보이지 않는 문제가 있어 자동으로 OpenGL로 전환합니다. 이 경우 Fedora에서는 `mesa-libEGL`과 `mesa-dri-drivers`가 필요합니다.

트레이 아이콘은 StatusNotifierItem(D-Bus)을 지원하는 패널이나 셸(예: Noctalia, Waybar)에 표시됩니다. 트레이가 없어도 프로그램은 계속 동작합니다.

창 안에서만 놀려면 명령 끝에 `-- --windowed`를, 튜토리얼을 다시 보려면 `-- --tutorial`을 붙이세요. 테스트는 `cargo test --release --locked`로 실행합니다.

### 웹 데모

홈페이지는 Astro와 WebAssembly로 만듭니다. Node.js 24와 Rust를 설치한 뒤 저장소 루트에서 실행하세요.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.122 --locked
npm --prefix web ci
npm --prefix web run dev
```

[로컬 사이트](http://localhost:4321/)에서 확인하세요. [번역 문구](web/words.json)를 바꾸면 네 언어의 페이지에 반영됩니다. `tools/web.sh`로 배포용 파일을 `dist/site/`에 만들 수 있습니다. 웹사이트는 Google 태그 관리자를 사용합니다.

### 릴리스와 배포

- `v1.2.3` 형식의 태그를 푸시하면 [릴리스 워크플로](.github/workflows/release.yml)가 태그의 버전으로 macOS arm64, Windows x64, Linux x64 앱을 빌드해 GitHub Releases에 올립니다. GitHub에서 직접 정식 릴리스를 게시한 경우에는 누락된 압축 파일만 추가합니다.
- 홈페이지는 GitHub에서 최신으로 지정한 릴리스의 압축 파일을 내려받습니다. [다운로드 주소](web/src/site.js)에 쓰는 파일명은 각 버전에서 동일하게 유지하세요.
- [웹 배포 워크플로](.github/workflows/web.yml)는 `main`에 웹사이트나 데모 관련 변경이 올라오거나 릴리스가 완료되면 실행됩니다. 최신 정식 릴리스에 macOS와 Windows용 ZIP, Linux용 tar.gz가 모두 준비된 경우에만 최신 `main`을 Vercel에 배포합니다.

처음 연결할 때는 Vercel 프로젝트의 루트 디렉터리를 저장소 최상위로 설정하고 `migu.mercen.net`을 연결하세요. GitHub의 `Release` 환경에 `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`를 시크릿으로 등록합니다. 중복 배포를 막기 위해 [Vercel 설정](vercel.json)에서 Git 자동 배포를 껐습니다.

## 밐빵이와 놀기

| 하고 싶은 일 | 이렇게 해 보세요 |
| --- | --- |
| 그네 태우기 | 커서를 흔들어 부른 뒤 매달리면 좌우로 움직이세요. 클릭하면 손을 놓습니다. |
| 다른 모니터로 옮기기 | 밐빵이를 들어서 원하는 화면으로 끌어가세요. 커서에 매달려 있을 때도 화면을 건널 수 있어요. |
| 창 위에 앉히기 | 발이 창 윗변보다 높을 때 놓으세요. 창을 옮기면 밐빵이도 따라갑니다. |
| 크기 바꾸기 | 메뉴 막대나 트레이에서 밐빵이 아이콘을 누르고 **설정 → 크기**에서 50%, 100%, 150%, 200% 중 하나를 고르세요. |
| 로그인할 때 자동 실행하기 | **설정 → 컴퓨터 시작 시 자동 실행**을 체크하세요. 체크를 해제하면 다음 로그인부터 자동 실행되지 않아요. |
| 달래기 | 머리 위를 짧게 오가며 쓰다듬어 주세요. |
| 소리 끄기 · 종료하기 | 밐빵이 아이콘을 누르고 **설정 → 효과음**을 끄거나 **밐빵이 종료**를 고르세요. |

macOS, Windows, X11에서는 주 모니터에서 시작합니다. 사용 중인 모니터를 분리하면 남아 있는 화면으로 돌아옵니다. Wayland에서는 컴포지터가 지정한 화면에서 동작합니다.

선택한 크기는 다음 실행에도 유지됩니다. 튜토리얼에서는 설명을 가리지 않도록 기본 크기로 표시합니다. 창 모드에서는 `S` 키로 네 가지 크기를 차례로 바꿀 수 있습니다.

자동 실행은 현재 사용자에게만 적용되며 기본값은 꺼짐입니다. Linux에서는 설치 옵션 `--autostart`와 같은 XDG 자동 시작 항목을 사용합니다. 컴포지터 설정에 직접 추가한 시작 명령은 트레이에서 해제할 수 없습니다.

데스크톱 모드에서는 커서 위치와 창의 위치·겹침 순서를 읽습니다. 창 내용을 캡처하거나 창 제목을 저장하지 않습니다. 동작 판단과 소리 재생은 기기에서 이루어집니다.

## 크레딧과 라이선스

디자인 **요메네** · [X](https://x.com/vocaloid_x39) · [Instagram](https://www.instagram.com/yomene_39/)

모델링 **BlueCu** · [X](https://x.com/B1ue_save)

Hatsune Miku © Crypton Future Media, INC. 2007 · [피아프로 캐릭터 라이선스](https://piapro.jp/license/pcl/summary)

[MIT 라이선스](LICENSE)는 소스 코드에만 적용됩니다. [크레딧과 이용 안내](CREDITS.md)
