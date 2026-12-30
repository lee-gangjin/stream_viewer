# Stream Viewer

상주 브라우저(WebView/Electron) 없이 **Rust 기반의 가볍고 빠른 네이티브 앱**으로 스트리밍을 시청하기 위해 만든 프로젝트입니다.  
**현재는 치지직(CHZZK)만 지원**합니다.

> 후원·충전·구독 결제·광고·드롭스 등 시청과 무관한 기능은 제외하고, **라이브 시청과 VOD 다시보기** 기본기에 집중합니다.  
> *(과거 SOOP 연동을 실험했으나 한국 IP 비그리드 CDN 화질 제한(540p)으로 제거하고 치지직 단일 뷰어로 정리했습니다.)*

---

## 모노레포 구조

```text
stream_viewer/
├── windows/                 # Rust + eframe/egui + libmpv 데스크톱 뷰어
├── android/                 # Kotlin + Jetpack Compose + Media3(ExoPlayer) 모바일 뷰어
├── .github/workflows/
│   ├── build.yml            # windows/** 변경 시 Windows .exe 빌드
│   └── android.yml          # android/** 변경 시 Android .apk 빌드
├── UI_GUIDELINES.md         # 다크 차콜(#141517/#212224/#2E3033) + 민트(#00FFA3) UI 기준
└── TODO.md                  # 현재 작업 현황 및 남은 검증 항목
```

---

## 플랫폼별 기능

### Windows (`windows/` — Rust + `egui` + `libmpv`)
- **낮은 메모리 사용량**: 상주 WebView 없이 `libmpv` OpenGL FBO 합성으로 렌더링 (로그인 시에만 일회성 WebView2 서브프로세스 실행 후 즉시 종료)
- **라이브 시청**: 그리드 없는 1080p60 직통 재생, LL-HLS / 일반 HLS 전환, 선호 해상도 유지, 라디오 모드(오디오 전용), 극장 모드(`W`), Always On Top(`A`), 실시간 복귀, 방송 경과 시간 표시
- **VOD 다시보기**: 최근 다시보기(`liveRewindPlaybackJson`) 및 일반 VOD(`neonplayer` 서명 `video/mp4` 직링크), 시크바·`-10s`/`+10s`·배속(`0.5x~2.0x`), 채널 `최신순`/`인기순`·`더보기`, URL 직접 입력 재생
- **탐색 & 편의**: 치지직 웹 스타일 접이식 사이드바(`240px` / `64px` 미니 레일), 오프라인 팔로잉 회색 표시(`streamer.openLive` 기준), 프사/스트리머명 클릭 → 채널(VOD) · 본문/제목 클릭 → 라이브 재생 분리, 홈 5카드 히어로 벤토 그리드, 최근 검색어
- **실시간 채팅**: 수신/공지/치즈콘·구독티콘(`gif` 디코딩 및 폴백 재파싱), 설정 팝업(글자 크기·타임스탬프·후원 표시), 스마트 자동 스크롤, `J` 포커스

### Android (`android/` — Kotlin + Jetpack Compose + Media3)
- **배터리 최적화 우선**: 하드웨어 가속 `Media3(ExoPlayer)` 디코딩, 채팅 WebSocket 제외, 라디오 모드, 재생 중에만 화면 켜짐 유지, 백그라운드 전환 시 자동 일시정지, PiP 지원, R8 최적화 릴리스 APK
- **지원 화면**: 홈(`인기순`/`최신순`, 카테고리 칩), 팔로잉(라이브 + 오프라인 회색), 검색(최근 검색어, URL 직재생), 채널(팔로우, 라이브 배너, VOD 정렬·`더보기`), 라이브/VOD 플레이어(화질 선호, LL-HLS/HLS, 배속·±10s, 전체화면, PiP), 내장 `WebView` 네이버 로그인

---

## 실행 방법

### Windows
실행 시 `libmpv-2.dll`을 동적으로 불러옵니다. 아래 위치 중 하나에 배치하면 영상이 재생됩니다.
1. `stream_viewer.exe`와 같은 폴더
2. `CHZZK_LIBMPV_PATH` 환경변수에 지정된 경로
3. 시스템 `PATH` (또는 `%LOCALAPPDATA%\Programs\Stream Tube\libmpv-2.dll`, `C:\Program Files\mpv\libmpv-2.dll`)

### Android
GitHub Releases에서 최신 `.apk`를 내려받아 설치합니다. (사이드로딩용 서명된 R8 릴리스 APK)

---

## 빌드 방법

### GitHub Actions (권장)
- **Windows**: `.github/workflows/build.yml` (`windows/**` 변경 시 자동 실행 — `cargo test` 및 release `.exe` 생성)
- **Android**: `.github/workflows/android.yml` (`android/**` 변경 시 자동 실행 — R8 최적화 `.apk` 생성)

### 로컬 개발 (Windows)
```powershell
cargo check --all-targets --manifest-path windows/Cargo.toml
cargo test --manifest-path windows/Cargo.toml
cargo build --release --manifest-path windows/Cargo.toml
```

---

## 유의사항

이 프로젝트는 개인 학습 및 시청 편의를 위한 **비공식 오픈소스 뷰어**이며, 네이버(NAVER) 및 치지직(CHZZK)과 무관합니다. 치지직 내부 API 변경에 따라 일부 기능이 동작하지 않을 수 있습니다.
