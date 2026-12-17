# stream_viewer 남은 작업 메모

기준 시점: `chzzk_viewer` → `stream_viewer` 구조 전환 (`src/platforms/{chzzk, soop}`), 저장소 `PRIVATE` 유지

---

## 1. 먼저 확인할 사항 (`b9` 실행 테스트)

- [ ] 최신 `stream_viewer-v0.1.0-b*.exe` (또는 이전 `chzzk_viewer-v0.1.0-b9.exe`) 실행 후 **팔로우 탭**에서 `0명` / `제목 없음` 문제가 해결되었는지 확인
- [ ] **네이버 로그인**(`--login` WebView2 서브프로세스) 및 성인 방송(19) 재생 확인
- [ ] 홈 / 검색 / 플레이어 하단 바에서 스트리머 이름·아바타 클릭 시 **채널 페이지** 이동 및 VOD 목록 표시 확인

---

## 1-1. 확인된 버그 (최우선 수정)

- [ ] **팔로우 변경이 실제 네이버 계정에 반영되지 않는 문제 (`src/platforms/chzzk/api.rs`, `src/ui.rs`)**
  - 증상: 로그인 상태에서 팔로우를 눌러도 뷰어 UI 상태만 바뀌는 것처럼 보이고, 실제 네이버(치지직) 계정 팔로우 목록에는 반영되지 않음
  - 확인/수정 포인트:
    - `set_follow`의 `POST/DELETE .../service/v1/channels/{channel_id}/follow` 요청 시 실제 브라우저가 보내는 필수 헤더(`Origin: https://chzzk.naver.com`, 플랫폼 헤더 등) · 엔드포인트 · 요청 바디 여부 확인 (DevTools 네트워크 캡처 대조)
    - 에러 발생 시 상단 바 우측(`auth_error`)에만 작게 뜨지 않고 채널 페이지/팔로우 버튼 근처에도 명확히 오류 표시
    - 팔로우 요청 후 서버 상태를 다시 조회(`fetch_channel_following` / `personalData`)해 **실제 계정 반영이 확인된 경우에만** UI 상태를 갱신하도록 변경

---

## 2. UI 수정 대기 항목 (우선순위 높음)

- [ ] **왼쪽 사이드바 글자 크기·깨짐 수정 (`src/ui.rs`)**
  - 현재 좌측 목록 카드의 제목·카테고리·시청자 수 등에 `.small()`(기본 작은 폰트)을 써서 `malgun.ttf` 한글이 작고 뭉개져 보임
  - 보조 텍스트 폰트 크기 상향(예: `12~13px` 이상 또는 `TextStyle::Small` 조정) 및 좁은 폭에서의 텍스트 줄바꿈/배치 여백 개선
- [ ] **치지직 웹(`chzzk.naver.com`) 기준 색감·배치 맞춤**
  - 진행 방법 A (`egui` 유지 + 초저램 우선): Chrome 실행 → `chrome://inspect/#remote-debugging` 에서 원격 디버깅 활성화 후, Chrome DevTools로 실제 치지직 웹의 색상·여백·카드 비율·채널 페이지/플레이어 하단 바 수치를 추출해 `src/ui.rs`에 1:1 반영
  - 진행 방법 B (웹급 UI 품질 최우선일 때 선택 검토): Rust + `libmpv` 백엔드는 유지하고 UI 레이어만 HTML/CSS 기반(예: Tauri / WebView2)으로 분리할지 결정 (단, RAM 약 100MB 내외 증가 감수 필요)

---

## 3. Phase 2 미구현 기능 (2-C / 2-D: 실시간 채팅)

- [ ] **실시간 채팅 WebSocket 엔진 (`src/platforms/chzzk/chat.rs`)**
  - `tokio` 없이 `tungstenite` (`native-tls`) 단일 백그라운드 스레드로 연결
  - `chats/access-token` 조회 → `wss://kr-ss*.chat.naver.com/chat` 접속(`cmd: 100`), Ping/Pong(`cmd: 0` / `10000`) 및 자동 재연결
  - 일반 채팅(`cmd: 93101`), 치즈 후원(`cmd: 93102`), 공지 파싱 및 채팅 전송(`cmd: 3101`)
- [ ] **우측 도킹 채팅 패널 (`src/ui/chat_panel.rs`)**
  - 플레이어 우측 `310~340px` 도킹 + 단축키 `C` 토글 (영상 영역과 겹치지 않게 분리)
  - 400~500건 링 버퍼로 메모리 상한 고정
  - 고정 공지 배너, 닉네임 색상/배지, 치즈콘·구독티콘(`{:emoji_id:}`) 인라인 렌더링, 이모지 피커, 한글 IME 입력창
- [ ] **메모리 점검**
  - 채팅 활성화 상태로 고화력 방송 30분 이상 시청하며 Chrome 대비 RAM 사용량 확인

---

## 4. 장기 전략: `stream_viewer` (치지직 + SOOP 통합)

- **진행 상태**: `src/platforms/mod.rs` (`PlatformProvider` 트레이트) + `src/platforms/chzzk/` + `src/platforms/soop/` 골격 분리 완료
- **권장 구조 (2개 별도 앱으로 짰다가 합치지 않고, 처음부터 1개 앱 내부 모듈 분리)**
  - 공통 코어 유지: `player`(libmpv), `ui`, `image_cache`, `auth/keyring` 저장소, CI 워크플로
  - 공통 플랫폼 트레이트(`PlatformProvider`) 정의:
    - 인기/팔로우 목록 조회, 검색, 스트림 URL(+필요 헤더) 해석, 채널/팔로우 토글, 채팅 스트림 연결
  - 플랫폼별 모듈 분리:
    - `src/platforms/chzzk/` (먼저 완성해 레퍼런스 구현으로 검증)
    - `src/platforms/soop/` (치지직 완성 후 동일 트레이트 규격으로 구현해 합병 작업 없이 바로 연결)
  - 통합 UI: `[전체 / 치지직 / SOOP]` 필터 및 통합 팔로우 목록 지원
- **SOOP 연동 시 사전 확인 필요 사항**
  - SOOP 로그인 인증(쿠키/토큰) 및 채널·생방송 API 스펙
  - HLS 스트림 URL + 필수 HTTP 헤더(`Referer`, `User-Agent` 등) 및 최고 화질 제한 여부
  - SOOP 실시간 채팅 WebSocket 프로토콜(치지직 JSON과 별도 패킷 파서 필요)

---

## 5. 운영·빌드 규칙 메모

- 로컬 PC에 MSVC/MinGW 링커가 없으므로 로컬 확인은 `cargo +stable-x86_64-pc-windows-gnu check --all-targets`, 최종 `.exe` 빌드와 `cargo test`는 GitHub Actions로 진행
- 빌드 결과물은 `target/releases/`에 버전명(`stream_viewer-v<버전>-b<빌드번호>.exe`)으로만 저장 (새 하위 폴더 생성 지양)
- Actions 스토리지 한도(Private 무료 0.5GB) 관리용 `retention-days: 3` 유지
