# `stream_viewer` 프로젝트 AGENTS 규칙

이 문서의 규칙은 전역 `AGENTS.md`와 함께 적용되며, 이 프로젝트에서는 아래 규칙을 최우선으로 준수합니다.

---

## 1. UI 구현·수정 시 `UI_GUIDELINES.md` 무조건 준수

모든 UI 작업(신규 화면/패널/위젯 추가, 기존 UI 수정, 리팩터링)을 시작하기 전에 반드시 [`UI_GUIDELINES.md`](./UI_GUIDELINES.md)를 먼저 읽고 전 항목을 따릅니다.

### 필수 준수 요약
1. **디자인 토큰 및 공통 위젯 사용**: 색상·간격(4px 그리드)·라운드·폰트 크기는 하드코딩(매직 넘버)하지 말고 `src/ui/theme.rs` 상수/헬퍼를 참조하며, 공통 컴포넌트(배지, 스크림, 원형 아바타, 아이콘 버튼, 필 버튼, 스켈레톤, 에러 배너 등)는 `src/ui/widgets.rs`를 재사용합니다.
2. **최소 폰트 크기 `12.0px` 강제**: `egui`의 `.small()` 또는 `12.0px` 미만 폰트를 절대 사용하지 않습니다.
3. **고정/추측 폭 계산 금지**: 텍스트·배지·상태 라벨 폭은 `text.len() * 7.0` 같은 어림계산이나 임의 고정 폭 대신 `Galley`(`layout_no_wrap` / `layout_job`)로 측정해 배치합니다.
4. **기본 `egui` 위젯 노출 및 회색 테두리 남용 금지**: 기본 `ui.button()`, 회색 테두리 박스, 딱딱한 사각 입력창 대신 `Surface Contrast`(`BG_APP` → `BG_PANEL` → `BG_SURFACE` → `BG_HOVER`)와 `Painter` + `ctx.animate_bool*` 호버/상태 전환으로 마감합니다.
5. **로딩 스켈레톤 및 명확한 에러 노출**: 로딩 중에는 단순 텍스트 한 줄 대신 스켈레톤 UI를 우선 사용하고, 오류는 우측 상단 작은 글씨에 숨기지 않고 동작 위치 근처 배너 또는 명확한 토스트로 표시합니다.
6. **모듈 분리 유지**: UI 코드는 단일 거대 파일로 뭉치지 않고 `src/ui/` 하위 기능별 모듈(`theme.rs`, `widgets.rs`, `top_bar.rs`, `sidebar.rs`, `home.rs`, `channel.rs`, `player_bar.rs`, `chat_panel.rs` 등)로 분리해 관리합니다.

---

## 2. 작업 전후 확인 및 빌드 규칙

- **작업 전**: [`UI_GUIDELINES.md`](./UI_GUIDELINES.md)와 [`TODO.md`](./TODO.md)의 현재 우선순위·완료 상태를 먼저 확인합니다.
- **작업 중/후**: [`UI_GUIDELINES.md`](./UI_GUIDELINES.md) §6 체크리스트를 하나씩 대조해 위반 사항(매직 넘버, `.small()`, 고정 폭, 누락된 스켈레톤 등)이 없는지 검토합니다.
- **검증**: 로컬 PC에 MSVC/MinGW 링커가 없을 수 있으므로 로컬에서는 `cargo +stable-x86_64-pc-windows-gnu check --all-targets` 통과를 확인하고, 최종 `.exe` 빌드 및 `cargo test`는 GitHub Actions로 진행합니다. 실행 화면을 직접 보지 않은 상태에서 시각적 완성도를 추측으로 보고하지 않습니다.
