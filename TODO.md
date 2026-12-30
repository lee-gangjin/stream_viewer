# stream_viewer 작업 현황 & TODO

앱 이름: `Stream Viewer` (`stream_viewer`) · 치지직(CHZZK) 전용 모노레포 (`windows/` + `android/`) · 저장소 `PRIVATE` 유지

---

## 1. Windows (`windows/`) 구현 완료

- [x] **치지직 API · 인증 연동 (`windows/src/platforms/chzzk/`)**
  - 인기·최신·카테고리·검색·팔로우 생방송 및 팔로잉 채널 전체(`size=505`, `streamer.openLive` 기준 라이브+오프라인) 조회
  - `ureq` v3 `RootCerts::PlatformVerifier`(Windows OS 루트 저장소) 적용으로 `apis.naver.com` `neonplayer` TLS 오류 해결
  - 채널 VOD `최신순` / `인기순` 정렬 및 페이지네이션(`더보기`, `total_pages` 기반)
  - `--login` WebView2 서브프로세스 기반 네이버 로그인 및 팔로우 추가/해제
- [x] **영상 플레이어 — 라이브 & VOD (`windows/src/player/mpv.rs`, `windows/src/ui/player_bar.rs`)**
  - `libmpv` OpenGL FBO 임베디드 재생, 1080p 및 LL-HLS / 일반 HLS 전환, 선호 해상도 유지
  - VOD 재생 (`liveRewindPlaybackJson` HLS + `neonplayer` JSON→HLS/MP4 추출, URL 직접 입력)
  - 네온 그린(`#00FFA3`) 하단 시크/진행 바, VOD `-10s`/`+10s` 스킵, 배속(`0.5x~2.0x`), `● 실시간`, 라디오 모드, 극장 모드(`W`), 링크 복사
- [x] **실시간 채팅 수신 · 도킹 패널 (`windows/src/platforms/chzzk/chat.rs`, `windows/src/ui/chat_panel.rs`)**
  - 수신/공지/이모티콘(`gif` 디코딩 + `known_emojis` 폴백 재파싱)/설정 팝업/스마트 스크롤(`↓ 새 메시지 보기`)/`J` 포커스/IME `Preedit` 보호
- [x] **UI (`UI_GUIDELINES.md` 적용)**
  - 치지직 다크 차콜 + 민트(`#00FFA3`), 접이식 사이드바(`240px` / `64px` 미니 레일 + 오프라인 회색 아바타), 히어로 5카드 벤토 그리드
  - 썸네일 캐시 상한 `384` + 최근 프레임 보호 LRU(`image_cache.rs`, 전체 방송 탭 점멸 수정) 및 `RootCerts::PlatformVerifier`
  - VOD `neonplayer` 서명된 `video/mp4` 직링크 우선 선택 (`_lsu_sa_` 누락 `.ts` `400` `"loading failed"` 수정)
  - 사이드바/추천 라이브/벤토 프사·스트리머명 클릭 → 채널(VOD), 본문/제목 클릭 → 라이브 재생 분리
  - Always On Top (`A`), 방송 경과 시간 표기 (`open_date`)
  - 최신 빌드 완료: `target/releases/stream_viewer-v0.1.0-b19.exe`

---

## 2. Android (`android/`) 신규 구현

- [x] **Kotlin + Jetpack Compose + Material 3 + Media3(ExoPlayer) + Native WebView**
  - 배터리 최적화 우선 (하드웨어 MediaCodec 디코딩, 읽기 전용 채팅(`ON_START`~`ON_STOP`/라디오/PiP/전체화면 시 자동 해제, 250ms 배치 갱신, 200줄 버퍼 상한), 라디오 모드, `FLAG_KEEP_SCREEN_ON` 재생 중만 유지, `ON_STOP` 일시정지, PiP, R8/minify)
  - 홈(`인기순`/`최신순`, 카테고리 칩, 프사/이름→채널), 팔로잉(라이브 + 회색 오프라인 `size=505`, `streamer.openLive`), 검색(최근 검색어, URL 직재생)
  - 채널(팔로우 토글, 라이브 배너, VOD `최신순`/`인기순` + `더보기`)
  - 플레이어(화질 선호, LL-HLS/HLS, 라디오 모드, VOD 시크바/±10s/배속, 전체화면, PiP, 링크 공유, 세로 모드 읽기 전용 실시간 채팅 + GIF/WebP 이모티콘 + 공지 + 숨기기 토글)
  - 네이버 로그인(`WebView` + `CookieManager` `NID_AUT`/`NID_SES`)
  - 인앱 자동 업데이트 (GitHub Releases 고정 피드 `stream_viewer-feed/latest.json`), 채팅 전송/후원/충전/구독/광고 제외
- [ ] **GitHub Actions `android.yml` APK 빌드 및 실기기 테스트**

- [x] **인앱 자동 업데이트 (GitHub Releases 고정 피드 `stream_viewer-feed/latest.json`)**
  - `.github/workflows/release.yml`: Windows `.zip` / Android `.apk` 병합 배포 (`concurrency: { group: stream_viewer-feed, cancel-in-progress: false }`, 자동 변경 노트)
  - 보안 검증: HTTPS + 동일 저장소 `releases/download/`, 수동 리다이렉트 최대 5회 + 허용 호스트, 피드 64KB / 패키지 1GB 상한, `size` + `sha256`, 필수 실행 파일(`stream_viewer.exe` / `AndroidManifest.xml`) 검증
  - Windows: 분리된 PowerShell 헬퍼(`helper-ready` 핸드셰이크) → 종료 → 교체·재실행 (`update_dialog.rs`)
  - Android: `FileProvider` + `REQUEST_INSTALL_PACKAGES` 시스템 설치 화면 호출 (`Updater.kt`, `UpdateDialog.kt`)

---

## 3. 남은 작업

- [ ] **Windows `b19` 실환경 확인**: 오프라인 팔로잉 회색 표시(`더보기`·미니 레일), `ABR_HLS` 이전 VOD 재생(TLS 오류 해소 여부), 프사→채널(VOD)/본문→라이브 동작 확인
- [ ] **Android 실기기 확인**: APK 설치 후 홈/팔로잉/검색/채널/VOD/라이브 재생, 네이버 로그인, PiP 및 배터리 체감 확인
- [ ] **Windows 채팅 전송 실환경 점검**: 한글 IME 입력 및 `cmd: 3101` 응답 확인
- [ ] **Windows 장시간 메모리 점검**: 30분 이상 시청 시 RAM 사용량 확인

---

## 4. 운영·빌드 규칙 메모

- `build.yml` (`windows/**` 변경 시) / `android.yml` (`android/**` 변경 시)로 분리 빌드
- 빌드 결과물은 `target/releases/`에 버전명(`stream_viewer-v<버전>-b<빌드번호>.exe` / `.apk`)으로만 저장
- Actions 스토리지 한도(Private 무료 0.5GB) 관리용 `retention-days: 3` 유지
