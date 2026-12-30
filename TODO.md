# stream_viewer 작업 현황 & TODO

앱 이름: `Stream Viewer` (`stream_viewer`) · 치지직(CHZZK) 전용 네이티브 데스크톱 뷰어 · 저장소 `PRIVATE` 유지

---

## 1. 구현 완료 기능

- [x] **치지직 API · 인증 연동 (`src/platforms/chzzk/`)**
  - 인기·최신·카테고리·검색·팔로우 생방송 및 팔로잉 채널 전체(`size=505`, `streamer.openLive` 기준 라이브+오프라인) 조회
  - `ureq` v3 `RootCerts::PlatformVerifier`(Windows OS 루트 저장소) 적용으로 `apis.naver.com` `neonplayer` TLS 오류 해결
  - 채널 VOD `최신순` / `인기순` 정렬 및 페이지네이션(`더보기`) 지원
  - `--login` WebView2 서브프로세스 기반 네이버 로그인 및 팔로우 추가/해제
- [x] **영상 플레이어 — 라이브 & VOD (`src/player/mpv.rs`, `src/ui/player_bar.rs`)**
  - `libmpv` OpenGL FBO 임베디드 재생, 1080p 및 LL-HLS / 일반 HLS 전환, 선호 해상도 유지(`preferred_height`)
  - VOD 재생 지원 (`liveRewindPlaybackJson` HLS + `neonplayer/vodplay/v2/playback` JSON→HLS/MP4 추출, URL 직접 입력 재생)
  - 네온 그린(`#00FFA3`) 하단 시크/진행 바, VOD `-10s`/`+10s` 스킵, 재생 속도(`0.5x~2.0x`), 실시간 이동 버튼(`● 실시간`), 라디오 모드(오디오 전용), 극장 모드(`W`), 링크 복사
  - 단축키 확장 (`Space`, `M`, `↑↓` 볼륨 ±5%, `←→` VOD ±10s, `W`, `C`, `J`, `T`, `A`, `F`)
- [x] **실시간 채팅 수신 · 도킹 패널 (`src/platforms/chzzk/chat.rs`, `src/ui/chat_panel.rs`)**
  - `tungstenite` (`native-tls`) 단일 백그라운드 스레드 연결, 지수 백오프 자동 재연결, 450건 링 버퍼
  - 일반 채팅(`cmd: 93101`), 치즈 후원(`cmd: 93102`), 공지(`15101`/`94008`), 치즈콘·구독티콘 인라인 렌더링
  - 채팅 설정 팝업(글자 크기 보통/크게, KST 타임스탬프 표시, 후원 메시지 표시 토글)
  - 스마트 자동 스크롤 & `↓ 새 메시지 보기` 플로팅 필, `J` 포커스, 한글 IME Preedit Enter 조합 보호
- [x] **치지직 웹 스타일 UI 리디자인 (`UI_GUIDELINES.md` 적용)**
  - 다크 차콜 팔레트(`#141517`/`#212224`/`#2E3033`) + 민트(`#00FFA3`) 포인트, 최소 `12.0px` 폰트, Galley 폭 측정, 스켈레톤/에러 배너
  - 접이식 좌측 사이드바(확장 `240px`: 팔로잉 라이브+오프라인 `더보기`, 인기 카테고리 / 축소 `64px` 미니 레일)
  - 홈 히어로 5카드 벤토 그리드(`인기순`/`최신순` 전환), 최근 검색어 저장/드롭다운, 창모드 영상 하단 정보 바
  - Always On Top (`A` 단축키 + 상단/플레이어 핀 토글), 방송 경과 시간 표기 (`open_date`)
  - SOOP(숲) 실험 연동 제거 후 치지직 단일 뷰어로 정리
  - 후원하기·충전·구독 결제·광고·드롭스 연동 UI는 제외

---

## 2. 남은 작업 (빌드/실행 검증 필요)

- [ ] **GitHub Actions 빌드 및 실환경 실행 테스트 (사용자 요청으로 아직 푸시/빌드 보류)**
  - 치지직 스타일 리디자인(미니 레일, 벤토 그리드, 하단 정보 바, 설정 팝업) 시각적 마감 및 한글 가독성 확인
  - 라이브 시청 기능(선호 해상도 유지, 라디오 모드, 극장 모드, `● 실시간`, 단축키, 링크 복사) 실동작 확인
  - VOD 재생(`liveRewindPlaybackJson` 최신 다시보기 + `neonplayer/vodplay/v2/playback` 일반 업로드 VOD) 시크바/배속/`더보기` 실동작 확인
- [ ] **채팅 전송(송신) 실환경 점검**
  - 한글 IME 입력 후 Enter 전송(Preedit 조합 중 방지 적용) 및 치지직(`cmd: 3101`) 실제 응답·오류 피드백 검증
- [ ] **장시간 메모리 점검**
  - 채팅 활성화 상태로 고화력 방송 30분 이상 시청하며 Chrome 대비 RAM 사용량 확인

---

## 3. 운영·빌드 규칙 메모

- 로컬 PC에 MSVC/MinGW 링커가 없으므로 로컬 확인은 `cargo +stable-x86_64-pc-windows-gnu check --all-targets`, 최종 `.exe` 빌드와 `cargo test`는 GitHub Actions로 진행
- `main` 푸시 시 `.github/workflows/build.yml`이 자동 실행됨 (`**.md`만 변경 시 제외)
- 빌드 결과물은 `target/releases/`에 버전명(`stream_viewer-v<버전>-b<빌드번호>.exe`)으로만 저장 (새 하위 폴더 생성 지양)
- Actions 스토리지 한도(Private 무료 0.5GB) 관리용 `retention-days: 3` 유지
