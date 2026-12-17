# Stream Viewer

브라우저(WebView/Electron) 없이 **순수 Rust 네이티브 GPU UI(`egui` / `eframe`) + `libmpv`**로 동작하는 초경량 멀티 스트리밍 데스크톱 뷰어입니다. (1차 지원: **치지직 CHZZK**, 확장 예정: **SOOP**)

## 아키텍처

- 공통 코어: `src/player/` (`libmpv` OpenGL FBO 합성), `src/ui.rs`, `src/image_cache.rs`
- 플랫폼 모듈 (`src/platforms/`): `PlatformProvider` 트레이트 아래 `chzzk/`, `soop/` 로 분리 구성

## 핵심 목표

- **낮은 RAM 사용량**: 상주 WebView를 쓰지 않고, `libmpv` 스트림 버퍼 상한 및 네이티브 OpenGL FBO 합성을 통해 브라우저 대비 메모리 점유를 최소화합니다.
- **그리드 없이 1080p60 직통 재생**: `p2pPath`를 거치지 않고 치지직 `live-detail` API의 CDN 직통 HLS/LL-HLS 스트림을 `libmpv`에 직접 연결합니다.
- **브라우저 기본기 우선**: 부가 기능보다 먼저, 브라우저 치지직에서 되던 탐색·시청·채팅·VOD/클립 기능이 빠짐없이 동작하는 것을 목표로 합니다.

---

## 현재 구현 현황 (Phase 1 PoC)

- 인기 생방송 목록 조회 및 채널 ID / `chzzk.naver.com/live/...` URL 입력 재생
- `libmpv-2.dll` 런타임 동적 로딩(`libloading`) 및 OpenGL FBO 기반 오버레이 렌더링
- LL-HLS(저지연) / 일반 HLS 전환 및 화질 트랙 선택
- 재생/일시정지(`Space`), 음소거(`M`), 볼륨 조절, 사이드바 토글(`T`), 전체화면(`F` 또는 더블클릭)

### 향후 로드맵

- **Phase 2 (라이브 완성)**: 일회성 WebView 로그인(`NID_AUT`/`NID_SES` 자동 추출 후 즉시 종료), 팔로우 사이드바, 통합 검색, 성인 인증 방송, 실시간 채팅 읽기/쓰기·이모지 피커·후원/공지 카드
- **Phase 3 (VOD & 클립)**: 채널 페이지, 다시보기 시킹/배속/이어보기, 클립, PiP 미니 플레이어
- **Phase 4 (확장)**: 멀티뷰, 전역 단축키, 방송 시작 알림/트레이

---

## 실행 방법 (Windows)

이 프로그램은 실행 시 `libmpv-2.dll`을 동적으로 불러옵니다. 아래 위치 중 하나에 `libmpv-2.dll`이 있어야 영상이 재생됩니다.

1. `stream_viewer.exe`와 같은 폴더
2. `CHZZK_LIBMPV_PATH` 환경변수에 지정된 경로
3. 시스템 `PATH` 경로 (또는 기본 폴백 경로: `%LOCALAPPDATA%\Programs\Stream Tube\libmpv-2.dll`, `C:\Program Files\mpv\libmpv-2.dll`)

---

## 빌드 방법

### GitHub Actions (권장)
`.github/workflows/build.yml`을 통해 `windows-latest` MSVC 환경에서 자동 빌드되며, Actions 탭에서 `stream_viewer-windows-x64` 아티팩트로 `stream_viewer` 실행 파일을 내려받을 수 있습니다.

### 로컬 개발 (Windows)
MSVC Build Tools(`link.exe`)가 설치된 환경에서는 아래 명령으로 빌드할 수 있습니다.

```powershell
cargo check --all-targets
cargo test
cargo build --release
```
