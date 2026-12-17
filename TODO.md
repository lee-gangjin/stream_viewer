# stream_viewer 작업 현황 & TODO

앱 이름: `Stream Viewer` (`stream_viewer`) · 치지직(CHZZK) 전용 네이티브 데스크톱 뷰어 · 저장소 `PRIVATE` 유지

---

## 1. 구현 완료 기능

- [x] **치지직 API · 인증 연동 (`src/platforms/chzzk/`)**
  - 인기·카테고리·검색·팔로우 생방송 및 채널/VOD 목록 조회
  - `--login` WebView2 서브프로세스 기반 네이버 로그인 및 팔로우 추가/해제 실제 반영 확인
- [x] **영상 플레이어 (`src/player/mpv.rs`, `src/ui/player_bar.rs`)**
  - `libmpv` OpenGL FBO 임베디드 재생, 1080p 및 LL-HLS / 일반 HLS 전환, 화질 선택
  - 유튜브 스타일 호버링 / 2.5초 유휴 페이드아웃 상·하단 플로팅 컨트롤 바
- [x] **실시간 채팅 수신 · 도킹 패널 (`src/platforms/chzzk/chat.rs`, `src/ui/chat_panel.rs`)**
  - `tungstenite` (`native-tls`) 단일 백그라운드 스레드 연결, 지수 백오프 자동 재연결, 450건 링 버퍼
  - 일반 채팅(`cmd: 93101`), 치즈 후원(`cmd: 93102`), 공지(`15101`/`94008`), 치즈콘·구독티콘 인라인 렌더링
- [x] **편의 기능 & UI (`UI_GUIDELINES.md` 적용)**
  - `UI_GUIDELINES.md` 디자인 토큰, 최소 `12.0px` 폰트, Galley 폭 측정, 스켈레톤 및 인라인 에러 배너 적용
  - Always On Top (`A` 단축키 + 상단/플레이어 핀 토글)
  - 방송 경과 시간 표기 (`open_date` → `1시간 23분째 방송 중`)
  - SOOP(숲) 실험 연동 제거 (한국 IP 비그리드 CDN 540p 제한) 후 치지직 단일 뷰어로 정리

---

## 2. 남은 작업

- [ ] **채팅 전송(송신) 실환경 점검 및 보완 (나중에 진행)**
  - 한글 IME 입력 후 Enter 전송 시 글자 미전송/조합 문제 점검 (`lost_focus` + IME 조합 확정 처리)
  - 치지직(`cmd: 3101`) 실제 채팅 송신 응답 및 오류 피드백 검증
- [ ] **SOOP 제거 빌드 실환경 실행 테스트**
  - `stream_viewer` 실행 후 상단 바·사이드바·치지직 1080p 재생·네이버 로그인·팔로우·Always On Top(`A`)·업타임 표기 동작 확인
- [ ] **장시간 메모리 점검**
  - 채팅 활성화 상태로 고화력 방송 30분 이상 시청하며 Chrome 대비 RAM 사용량 확인
- [ ] **VOD 재생 지원 (Phase 3)**
  - 채널 페이지 `최근 동영상 (VOD)` 카드 클릭 시 실제 VOD 스트림 재생 연동

---

## 3. 운영·빌드 규칙 메모

- 로컬 PC에 MSVC/MinGW 링커가 없으므로 로컬 확인은 `cargo +stable-x86_64-pc-windows-gnu check --all-targets`, 최종 `.exe` 빌드와 `cargo test`는 GitHub Actions로 진행
- 빌드 결과물은 `target/releases/`에 버전명(`stream_viewer-v<버전>-b<빌드번호>.exe`)으로만 저장 (새 하위 폴더 생성 지양)
- Actions 스토리지 한도(Private 무료 0.5GB) 관리용 `retention-days: 3` 유지
