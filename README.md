# Desktop Migu · GNOME Wayland 포크

[mercen-lee/desktop-migu](https://github.com/mercen-lee/desktop-migu)를 포크해 GNOME Wayland의 바탕화면에서도 밐빵이가 돌아다니게 한 버전입니다. 캐릭터와 앱은 모두 원작자의 작업이며, 원본 README는 [아래](#desktop-migu)에 있습니다.

| 창 위에 앉기 | 커서에 매달려 그네 타기 |
| :---: | :---: |
| <img src="docs/images/sit.webp" alt="GNOME 텍스트 편집기 창 위에 앉아 있는 밐빵이" width="400"> | <img src="docs/images/swing.webp" alt="마우스 커서에 매달려 웃고 있는 밐빵이" width="400"> |

## 원본과 다른 점

- **GNOME Wayland 지원**: 원본은 Wayland에서 창 모드로만 열립니다. 여기서는 작은 셸 확장이 커서와 창의 위치를 알려 주어 바탕화면에서 놀고 창 위에 앉습니다.
- **상단 막대 메뉴**: 트레이 아이콘을 보여 주는 확장이 없으면 소리, 홈페이지, 종료 메뉴가 상단 막대에 나타납니다.

  <img src="docs/images/menu.webp" alt="상단 막대의 밐빵이 아이콘과 효과음, 공식 홈페이지, 종료 메뉴" width="300">

- **모니터 이동**: Linux에서는 밐빵이를 들거나 커서에 매단 채 다른 모니터로 데려갈 수 있습니다.
- **확장으로 켜고 끄기**: 확장을 켜면 밐빵이가 나타나고 끄면 사라집니다. 로그인할 때도 함께 시작합니다. 앱이 없으면 설치 방법을 알려 줍니다.
- **앱으로 설치**: Linux에서 앱 목록에 등록해 터미널 없이 열 수 있고, 여러 번 열어도 한 마리만 나옵니다.
- **소리 출력**: Linux에서는 PipeWire나 PulseAudio를 먼저 사용해 시스템에서 고른 출력 장치로 소리가 납니다.

## GNOME에서 실행하기

이 포크는 빌드된 파일을 배포하지 않습니다. 아래 원본 README의 ZIP에는 이 변경이 들어 있지 않으니 소스에서 빌드하세요. [Rust와 Cargo](https://rustup.rs/), ALSA와 X11 개발 라이브러리, Xwayland가 필요합니다.

1. 저장소를 받아 앱과 확장을 설치합니다. 현재 사용자에게만 설치하며 관리자 권한은 필요하지 않습니다.

   ```sh
   git clone https://github.com/warwickpark/desktop-migu-gnome.git
   cd desktop-migu-gnome
   tools/install-linux.sh
   ```

2. 로그아웃했다가 다시 로그인합니다.
3. 밐빵이가 나타납니다. 메뉴에서 종료했다면 앱 목록에서 **Desktop Migu**를 열거나 확장을 껐다 켜세요. 튜토리얼은 앱 아이콘을 오른쪽 클릭하면 다시 볼 수 있습니다.

업데이트하려면 저장소를 새로 받은 뒤 설치 스크립트를 다시 실행하고, 확장이 바뀌었다면 재로그인하세요. 앱은 `tools/install-linux.sh --uninstall`로, 확장은 `gnome-extensions uninstall migu@mercen.net`으로 지웁니다.

### 확장 패키지로 설치하기

`tools/package-gnome.sh`는 커밋하고 푸시한 상태에서 `dist/migu@mercen.net.shell-extension.zip`을 만듭니다. 이 파일만 있으면 저장소 없이 설치할 수 있습니다.

1. `gnome-extensions install migu@mercen.net.shell-extension.zip`을 실행하고 재로그인한 뒤 확장을 켭니다.
2. 앱이 없다는 알림에서 **터미널에서 설치**를 누릅니다. 확장과 같은 버전의 소스를 받아 빌드하며, 끝나면 밐빵이가 나타납니다. 필요한 도구가 없으면 무엇을 설치해야 하는지 알려 줍니다.

   <img src="docs/images/notice.webp" alt="밐빵이 앱을 설치해 달라는 GNOME 알림과 터미널에서 설치, 명령 복사 버튼" width="450">

확장을 업데이트한 뒤 앱도 맞추려면 `sh ~/.local/share/gnome-shell/extensions/migu@mercen.net/install.sh`를 실행하세요. 받은 소스는 `~/.cache/desktop-migu`에 남으며 지워도 됩니다.

### 설치하지 않고 실행하기

설치하지 않고 실행하려면 `tools/install-gnome.sh`로 확장만 설치하고 재로그인한 뒤 `cargo run --release --locked`를 쓰세요. 창 모드로 열리면 `gnome-extensions info migu@mercen.net`으로 확장이 켜져 있는지 확인하세요.

## 알아둘 점

- GNOME 51.2에서 확인했습니다. 확장은 GNOME 46\~51에 설치할 수 있지만, 현재 버전을 46\~50에서 확인하지는 않았습니다.
- 화면 배율 100%를 기준으로 만들었습니다. 다른 배율에서는 위치가 어긋날 수 있습니다.
- 앱을 켜면 주 모니터에서 시작합니다. 혼자 걸어서 다른 모니터로 가거나, 다른 모니터에서 부를 때 오지는 않습니다.
- 확장이 켜져 있는 동안에는 같은 세션의 다른 앱도 D-Bus로 커서와 창의 위치를 읽을 수 있습니다. 창 제목과 앱 이름은 내보내지 않습니다.
- GNOME이 아닌 Wayland 환경에서는 원본처럼 창 모드로 열립니다.

---

# Desktop Migu

<img align="right" src="web/public/images/still.png" alt="앉아 있는 밐빵이" width="160">

커서에 매달려 그네를 타고 창 위에 걸터앉는 3D 데스크톱 펫, **밐빵이**입니다.
Rust와 wgpu로 만든 하츠네 미쿠 비공식 팬 프로젝트입니다.

커서를 좌우로 두세 번 흔들어 보세요. 밐빵이가 달려와 두 손으로 커서를 잡으면 천천히 그네를 태워 주세요. 너무 세게 흔들어서 토라졌다면 머리를 살살 쓰다듬어 주세요.

## 실행하기

[Mac용 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-macOS-arm64.zip) 또는 [Windows용 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Windows-x64.zip)을 받아 압축을 풀고 `Desktop Migu.app` 또는 `Desktop Migu.exe`를 여세요.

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
| Linux | 빌드에 ALSA와 X11 개발 라이브러리가 필요합니다. 데스크톱 모드는 컴포지터와 EWMH 창 관리자가 있는 X11에서 동작합니다. GNOME Wayland는 [위의 안내](#gnome에서-실행하기)를 따르고, 그 밖의 Wayland에서는 창 모드로 열립니다. |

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

- `v1.2.3` 형식의 태그를 푸시하면 [릴리스 워크플로](.github/workflows/release.yml)가 태그의 버전으로 macOS arm64와 Windows x64 앱을 빌드해 GitHub Releases에 올립니다. GitHub에서 직접 정식 릴리스를 게시한 경우에는 누락된 ZIP만 추가합니다.
- 홈페이지는 GitHub에서 최신으로 지정한 릴리스의 ZIP을 내려받습니다. [다운로드 주소](web/src/site.js)에 쓰는 파일명은 각 버전에서 동일하게 유지하세요.
- [웹 배포 워크플로](.github/workflows/web.yml)는 `main`에 웹사이트나 데모 관련 변경이 올라오거나 릴리스가 완료되면 실행됩니다. 최신 정식 릴리스에 macOS와 Windows ZIP이 모두 준비된 경우에만 최신 `main`을 Vercel에 배포합니다.

처음 연결할 때는 Vercel 프로젝트의 루트 디렉터리를 저장소 최상위로 설정하고 `migu.mercen.net`을 연결하세요. GitHub의 `Release` 환경에 `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`를 시크릿으로 등록합니다. 중복 배포를 막기 위해 [Vercel 설정](vercel.json)에서 Git 자동 배포를 껐습니다.

## 밐빵이와 놀기

| 하고 싶은 일 | 이렇게 해 보세요 |
| --- | --- |
| 그네 태우기 | 커서를 흔들어 부른 뒤 매달리면 좌우로 움직이세요. 클릭하면 손을 놓습니다. |
| 창 위에 앉히기 | 발이 창 윗변보다 높을 때 놓으세요. 창을 옮기면 밐빵이도 따라갑니다. |
| 달래기 | 머리 위를 짧게 오가며 쓰다듬어 주세요. |
| 소리 끄기 · 종료하기 | 메뉴 막대나 트레이의 밐빵이 아이콘을 누르세요. |

데스크톱 모드에서는 커서 위치와 창의 위치·겹침 순서를 읽습니다. 창 내용을 캡처하거나 창 제목을 저장하지 않습니다. 동작 판단과 소리 재생은 기기에서 이루어집니다.

## 크레딧과 라이선스

디자인 **요메네** · [X](https://x.com/vocaloid_x39) · [Instagram](https://www.instagram.com/yomene_39/)

모델링 **BlueCu** · [X](https://x.com/B1ue_save)

Hatsune Miku © Crypton Future Media, INC. 2007 · [피아프로 캐릭터 라이선스](https://piapro.jp/license/pcl/summary)

[MIT 라이선스](LICENSE)는 소스 코드에만 적용됩니다. [크레딧과 이용 안내](CREDITS.md)
