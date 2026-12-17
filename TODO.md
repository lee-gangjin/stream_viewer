# stream_viewer 남은 작업 메모

기준 시점: `chzzk_viewer` → `stream_viewer` 구조 전환 (`src/platforms/{chzzk, soop}`), 저장소 `PRIVATE` 유지

---

## 1. 먼저 확인할 사항 (`b9` 실행 테스트)

- [ ] 최신 `stream_viewer-v0.1.0-b*.exe` (또는 이전 `chzzk_viewer-v0.1.0-b9.exe`) 실행 후 **팔로우 탭**에서 `0명` / `제목 없음` 문제가 해결되었는지 확인
- [ ] **네이버 로그인**(`--login` WebView2 서브프로세스) 및 성인 방송(19) 재생 확인
- [ ] 홈 / 검색 / 플레이어 하단 바에서 스트리머 이름·아바타 클릭 시 **채널 페이지** 이동 및 VOD 목록 표시 확인

---

## 1-1. 확인된 버그 (최우선 수정)

- [x] **팔로우 변경이 실제 네이버 계정에 반영되지 않는 문제 (`src/platforms/chzzk/api.rs`, `src/ui/`)**
  - 반영 완료:
    - `apply_common_headers`에 `Origin: https://chzzk.naver.com`, `Front-Client-Platform-Type: PC`, `Front-Client-Product-Type: web` 등 브라우저 필수 헤더 추가
    - `set_follow`에서 HTTP 상태 코드/에러 메시지 검사 후 `fetch_channel_following` 재조회로 **실제 네이버 계정 반영이 확인된 경우에만** UI 상태를 갱신하도록 수정
    - 팔로우/인증 오류 시 채널 페이지(`auth_error` 인라인 배너), 플레이어 토스트, 홈 우하단 토스트로 명확히 표시

---

## 2. UI 수정 대기 항목 (우선순위 높음)

- [x] **왼쪽 사이드바 글자 크기·깨짐 수정 (`src/ui/sidebar.rs`, `src/ui/theme.rs`)**
  - 반영 완료: `.small()` 제거 및 전체 최소 폰트 `12.0px` 고정, `malgunbd.ttf` Bold 패밀리 분리, 고정 `52px` 행·원형 아바타·세그먼트 탭 적용
- [x] **치지직 웹(`chzzk.naver.com`) 기준 색감·배치 맞춤 (`UI_GUIDELINES.md` 반영)**
  - 반영 완료: `src/ui/` 하위 모듈 분리, 쿨 다크 표면 계층(`BG_APP`~`BG_HOVER`) + `#00FFA3` 포인트, 16:9 썸네일 하단 그라데이션 스크림, 유튜브 스타일 호버링/2.5초 유휴 페이드아웃 플로팅 플레이어 컨트롤 바 적용
  - (참고: 실제 실행 화면 스크린샷 기반 미세 조정은 실행 테스트 시 추가 확인)

---

## 3. Phase 2 미구현 기능 (2-C / 2-D: 실시간 채팅)

- [x] **실시간 채팅 WebSocket 엔진 (`src/platforms/chzzk/chat.rs`)**
  - 반영 완료: `tokio` 없이 `tungstenite` (`native-tls`) 단일 백그라운드 스레드로 연결
  - `chats/access-token` 조회 → `wss://kr-ss*.chat.naver.com/chat` 접속(`cmd: 100`), 최근 채팅 조회(`cmd: 5101`/`15101`), Ping/Pong(`cmd: 0` / `10000`) 및 지수 백오프 자동 재연결
  - 일반 채팅(`cmd: 93101`), 치즈 후원(`cmd: 93102`), 공지 파싱(`15101`/`94008`) 및 채팅 전송(`cmd: 3101`)
- [x] **우측 도킹 채팅 패널 (`src/ui/chat_panel.rs`)**
  - 반영 완료: 플레이어 우측 `324px` 도킹 + 단축키 `C` 및 컨트롤 바 토글 (영상 영역과 겹치지 않게 분리)
  - 450건 링 버퍼(`MAX_CHAT_MESSAGES`)로 메모리 상한 고정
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
