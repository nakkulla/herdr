---
scope:
  - src/client/shell/
  - src/config/model.rs
  - FORK.md
---

# 사이드바 접기·펴기 버튼을 넓은 덩어리로 키운다 (herdr-el6)

## 1. 배경과 목표

사이드바를 접고 펴는 버튼은 한 칸짜리 글자다. 펼친 사이드바의 `«`는 오른쪽 아래 1칸, 접힌 막대의 `»`는 맨 아래 줄
가운데 1칸만 눌린다. 마우스로도 맞히기 어렵고, 휴대폰 SSH 화면에서 손가락으로는 거의 못 누른다. herdr 설정에는
버튼 크기 항목이 없고, 원본은 기능 요청을 받지 않아 포크에서 한다.

목표: 설정 값 하나로 버튼을 "사이드바 맨 아래 몇 줄 × 폭 전체" 덩어리로 키운다. 펼친 사이드바와 접힌 막대에 같은
값이 적용되고, 펼친 버튼에는 단축키 안내를 곁들인다. 설정 키가 없으면 원본과 똑같이 그리고 똑같이 눌린다
(FORK.md 충돌 규칙 4).

사용자 결정(2026-12-03):
- 글자 버튼을 얹거나 한 줄만 떼는 안 대신, 폭과 높이를 함께 키운 덩어리 버튼으로 한다. 휴대폰에서도 눌려야 한다.
- 펼친 사이드바와 접힌 막대를 같은 방식으로 키운다.
- 높이(줄 수)는 설정 파일에 숫자로 적어 조절한다. 처음에는 2로 켠다.

## 2. 검증된 전제

기준 커밋 `62028fc46ded6dfaf8ed40ae99501f089b575b7b`.

- 펼친 사이드바의 접기 버튼은 `(오른쪽 끝−2, 맨 아래 줄)`의 1칸짜리 판정 사각형이고 그 칸에 `«`를 그린다. Bead 본문의 "두 칸"은 실제와 다르다 — src/client/shell/sidebar.rs:442-456, src/client/shell/endpoint_sidebar.rs:566-580
- 접힌 막대의 펴기 버튼은 맨 아래 줄 가운데의 1칸짜리 판정 사각형이고 `»`를 그린다 — src/client/shell/sidebar.rs:173-197, src/client/shell/endpoint_sidebar.rs:217-235
- 사이드바는 네 함수 중 하나가 그린다: 엔드포인트가 둘 이상이면 `endpoint_sidebar`의 접힌·펼친 함수, 아니면 `sidebar`의 접힌·펼친 함수. 사이드바 폭이 0이면 아무것도 그리지 않는다 — src/client/shell/render.rs:270-311
- 접힌 막대 폭은 `compact` 모드 4칸, `hidden` 모드 0칸이고, 터미널 폭이 `mobile_width_threshold` 이하면 사이드바가 없는 한 줄 화면을 쓴다 — src/client/shell/config.rs:393-407
- 펼친 사이드바는 위 구역(spaces)과 아래 구역(agents)으로 나뉘고, 아래 구역은 사이드바 맨 아래 줄까지 간다. 버튼 위치는 아래 구역이 아닌 사이드바 전체 사각형에서 계산한다 — src/ui/sidebar.rs:50-66, src/client/shell/sidebar.rs:214-215, src/client/shell/sidebar.rs:433-447
- 아래 구역의 에이전트 목록 본문은 구역 머리 3줄 아래부터 구역 끝까지다 — src/client/shell/agent_sidebar.rs:165-170
- 접힌 막대는 내용 높이가 7줄 미만이면 아래 구역 없이 위 구역만 쓴다. 엔드포인트 하나일 때는 아래 구역의 마지막 줄을 버튼용으로 비워 두고, 여럿일 때는 비우지 않는다 — src/client/shell/sidebar.rs:27-45, src/client/shell/sidebar.rs:124-129, src/client/shell/endpoint_sidebar.rs:209-216, src/client/shell/endpoint_agents.rs:13
- 왼쪽 클릭은 접기·펴기 판정을 가장 먼저 검사하고, 그 뒤에 폭 구분선·스크롤바·에이전트 줄을 본다. 판정 사각형 안이면 접힘 상태를 뒤집고 저장한다 — src/client/shell/mouse.rs:1944-1953
- 폭을 끄는 구분선 판정은 펼친 사이드바의 맨 오른쪽 열 전체이고, 접힌 막대에는 없다 — src/client/shell/sidebar.rs:209-213, src/client/shell/endpoint_sidebar.rs:247
- 엔드포인트 하나인 접힌 막대의 `»`는 업데이트 알림이 있으면 강조색·굵게 그린다 — src/client/shell/sidebar.rs:189-196, src/client/shell/global_menu.rs:9-11
- `mouse_capture`가 꺼져도 버튼 글자는 그리고 판정 사각형도 비우지 않는다 — src/client/shell/render.rs:324-339
- 사이드바 배경과 오른쪽 구분선은 한 함수가 칠한다 — src/client/shell/render.rs:16-29
- 클라이언트 설정 `ClientShellConfig`는 `[ui]` 값으로 만들고 재적재 때 다시 채운다. 구조체 리터럴로 만드는 곳은 없다 — src/client/shell/state.rs:15-53, src/client/shell/config.rs:113-121, src/client/shell/config.rs:338-366, `rg -n "ClientShellConfig \{" src`
- 재적재는 `herdr server reload-config` 또는 재적재 키로 일어나고 화면을 다시 띄우지 않고 반영된다 — src/cli/server.rs:17, src/client/config_reload.rs:57, src/client/shell/config.rs:71
- `[ui]` 설정 구조체와 기본값 — src/config/model.rs:965-975, src/config/model.rs:1228-1232
- `pub(crate)` 설정 필드는 원본 설정 문서 검사가 건너뛴다(`pub name:` 필드만 읽음) — scripts/config_reference_check.py:35
- `toggle_sidebar` 기본 바인딩은 `prefix+b`이고, 라벨은 바인딩마다 따로 있으며 prefix 바인딩은 `prefix+<키>` 꼴이다 — src/config/model.rs:1209, src/config/keybinds.rs:267-281, src/config/keybinds.rs:1157-1158
- 사이드바 기본 폭은 26칸, 최소 폭은 18칸이다 — src/config/model.rs:1228-1229
- 원본 테스트 둘이 판정 사각형 위치의 글자와 색을 확인한다 — src/client/shell/tests/endpoints.rs:354-369, src/client/shell/tests/startup_overlays.rs:692-698
- 포크의 클라이언트 쪽 선례: 본문은 새 파일, 원본에는 `mod` 한 줄과 호출 몇 줄 — src/client/shell/fork_workspace_menu.rs:1-10, src/client/shell.rs:19
- 지금 운영 설정은 사이드바를 접힌 채 시작하고 `sidebar_collapsed_mode`를 적지 않는다(`compact`) — `rg -n "sidebar" ~/.config/herdr/config.toml`
- 격리 시험에서 설정 파일 경로는 환경 변수 `HERDR_CONFIG_PATH`로 바꾼다 — `rg -n "HERDR_CONFIG_PATH" src`

## 3. 설계

### 3.1 설정

`[ui]`에 `sidebar_toggle_rows`를 더한다. 0 이상의 정수, 기본 0. `pub(crate)` 필드이고 원본 `docs/`에 적지 않는다.

- 0(또는 키 없음): 원본 모양과 원본 판정. 아무것도 달라지지 않는다.
- 1 이상: 그 줄 수만큼의 넓은 버튼을 그린다.

값은 클라이언트 설정에 실리고, 설정 재적재에 반영되어 다음 화면부터 적용된다.
정수가 아닌 값이나 음수는 원본의 설정 오류 처리(그 구역의 이전 값 유지와 진단 표시)를 그대로 따른다.

결정: 키는 `[ui]`에 둔다 — 버튼 크기는 화면마다의 표시 상태이고 서버가 공유할 사실이 아니다(AGENTS.md 런타임/클라이언트 경계).
결정: 켜고 끄는 값 대신 줄 수 숫자 하나로 둔다 — 휴대폰에서 부족하면 코드를 고치지 않고 숫자만 올린다(대안: 2줄 고정 + 켜기 값; 사용자 결정).

### 3.2 버튼 영역

넓은 버튼은 사이드바의 맨 아래 R줄을 차지한다.

- 펼친 사이드바: 맨 아래 R줄 × 내용 폭(사이드바 폭에서 오른쪽 구분선 열을 뺀 폭). 구분선 열은 빼므로 버튼 줄에서도
  폭 끌기와 구분선 더블클릭이 원본대로 동작한다.
- 접힌 막대(`compact`): 맨 아래 R줄 × 막대 폭 전체(4칸). 접힌 막대의 오른쪽 열에는 다른 클릭 대상이 없다.

R은 설정값과 "아래 구역에서 뗄 수 있는 줄 수" 중 작은 값이다. 뗄 수 있는 줄 수는 펼친 사이드바에서 아래 구역 높이에서
머리 3줄을 뺀 값, 접힌 막대에서 아래 구역 높이다. R이 0이면(창이 아주 낮거나 접힌 막대에 아래 구역이 없을 때) 그
화면은 원본 모양과 원본 판정으로 그린다.

버튼 줄은 버튼 전용이다. 에이전트 목록의 줄, 본문 영역, 스크롤바, 클릭 영역은 모두 버튼 위에서 끝난다. 목록은 버튼
줄 수만큼 짧아지고, 가려지는 줄이나 버튼에 클릭을 뺏기는 에이전트 줄이 없다.

### 3.3 모양

- 버튼의 모든 칸을 사이드바 배경과 구별되는 배경색으로 칠한다(예: 탭 줄이 쓰는 `palette.surface0`).
- 펼친 사이드바: 버튼의 줄마다 왼쪽에 `«`를 그리고, 첫 줄에는 ` « hide` 글자와 오른쪽 끝의 단축키 안내를 그린다.
- 접힌 막대: 버튼의 줄마다 원본과 같은 가운데 열에 `»`를 그린다. 글자와 단축키 안내는 없다.
  오른쪽 구분선 열은 눌리기만 하고 구분선 그림은 그대로 둔다.
- 단축키 안내는 `toggle_sidebar`의 첫 번째 바인딩 라벨이다(기본 `prefix+b`). `hide` 글자와 한 칸 이상 떨어져 들어갈
  때만 그리고, 안 들어가거나 바인딩이 없으면 안내만 뺀다.
- 원본이 `»`를 강조색·굵게 그리는 조건에서는 넓은 버튼의 `»`도 같은 스타일로 그린다.
- `mouse_capture`가 꺼져 있어도 넓은 버튼은 그대로 그린다. 원본도 이때 글자를 그리고, 단축키 안내는 여전히 쓸모가 있다.

결정: 글자는 `hide`로 한다 — 사이드바의 기존 글자(`new`, `menu`)와 같은 소문자 영어이고, 최소 폭 18칸에서도 기본 단축키 안내와 함께 들어간다(대안: `collapse`; 최소 폭에서 안내가 빠진다).

화면 예(줄 수 2, 폭 26):

```
 ◐ herdr                 │
   claude · idle         │
 « hide         prefix+b │
 «                       │
```

### 3.4 클릭

버튼 영역 어디를 왼쪽 클릭해도 원본 버튼을 누른 것과 같은 일이 일어난다: 접힘 상태가 바뀌고, 수동 표시와 저장, 화면
크기 재계산이 원본과 같다. 접기·펴기 판정은 원본이 가장 먼저 검사하므로 판정 사각형만 넓히면 되고, 마우스 처리
코드는 고치지 않는다.

### 3.5 코드 배치

본문은 새 파일 하나(예: `src/client/shell/fork_sidebar_toggle.rs`)에 둔다. 원본 파일에 더하는 것(예상):

- `src/config/model.rs`: 필드와 기본값.
- `src/client/shell/state.rs`·`config.rs`: 클라이언트 설정 필드, 생성과 재적재 반영.
- `src/client/shell.rs`: `mod` 한 줄.
- `src/client/shell/sidebar.rs`·`endpoint_sidebar.rs`: 네 렌더 함수에서 구역을 나눈 직후 아래 구역을 줄이는 한 줄씩.
- `src/client/shell/render.rs`: 사이드바를 그린 뒤 버튼을 덧그리고 판정 사각형을 바꾸는 호출 한 줄.

`src/client/shell/mouse.rs`와 원본 테스트는 고치지 않는다. 기존 줄을 고치지 않고 새 줄만 더한다. `FORK.md`
"포크 변경 목록"에 한 줄을 더한다.

성능: 더하는 일은 화면 한 번에 한 번, 버튼 칸 수(폭 × R)에 비례한다. 창·탭·작업공간 수에 비례하는 루프 안이 아니므로
렌더 확장성 측정(`just bench-render-scale`)은 필수가 아니다.

## 4. 테스트와 검증

새 포크 모듈의 테스트로 더하고 원본 테스트는 고치지 않는다. 화면을 합성하고 마우스 입력을 넣는 기존 클라이언트
테스트 방식을 쓰며 PTY가 필요 없다. 엔드포인트가 하나일 때와 여럿일 때를 모두 본다.

- 기본값(0)에서는 판정 사각형과 그린 글자가 원본과 같다.
- 줄 수 2, 펼친 사이드바: 판정 사각형이 맨 아래 2줄 × 내용 폭이고, 네 모서리 칸 어느 것을 눌러도 접힌다.
- 줄 수 2, 접힌 막대: 판정 사각형이 맨 아래 2줄 × 막대 폭이고, 어느 칸을 눌러도 펴진다.
- 에이전트가 넘치는 목록에서도 에이전트 클릭 영역, 목록 본문, 스크롤바가 버튼 줄과 겹치지 않는다.
- 펼친 사이드바의 버튼 줄에서 오른쪽 구분선 열을 누르면 접히지 않고 폭 끌기가 시작된다.
- 단축키 안내: 기본 폭에서 보이고, 최소 폭보다 좁혀 안 들어가면 안내만 빠지고 `hide`는 남는다. 바인딩이 여럿이면
  첫 번째만, 없으면 안내가 없다.
- 업데이트 알림이 있을 때 접힌 막대의 넓은 버튼 `»`가 강조색이다.
- 높이가 모자라면 R이 줄고, 뗄 줄이 없으면 원본 모양이다.
- 설정 재적재로 0 ↔ 2를 오가면 다음 화면에 반영된다.
- 설정 파싱: 기본 0, 적은 값 읽기.

검증 묶음:
1. `repo-ops/script/verify`(lint + nextest 전체).
2. 착지 전 격리 세션 시험(FORK.md "빌드 도구"의 방식): `HERDR_*` 환경을 지우고 `sidebar_toggle_rows = 2`를 적은 임시
   설정(`HERDR_CONFIG_PATH`)으로 릴리스 빌드의 이름 있는 세션을 herdr 창에 띄운다. 그 창의 화면을 읽어 펼친 상태와
   접힌 상태의 버튼이 2줄로 보이는지, 단축키 안내가 보이는지 확인한다. 클릭은 그 창에 SGR 마우스 입력을 보내 버튼
   가장자리 칸에서 접힘·펴짐이 일어나는지 본다. 창 폭을 약 80칸(세로 휴대폰 화면)으로 줄여서도 한 번 본다. 마우스
   입력을 보낼 수 없으면 위 단위 테스트를 클릭 증거로 삼고 그 사실을 보고한다. 시험 세션은 끝나면 멈추고 그 세션
   폴더를 지운다.
3. 착지 뒤 `repo-ops/script/deploy` 결과에서 설치·되읽기와 무중단 교체 결과를 기록한다.
4. 운영 설정에서 켜고 실제 화면(Mac과 휴대폰)에서 확인하는 일은 아래 dotfiles 형제 Bead가 한다.

## 5. 결정 (ADR 후보)

- 접기·펴기 버튼 크기를 포크 클라이언트 설정 `[ui] sidebar_toggle_rows`로 소유 — 키를 지우면 원본 모양으로 돌아가 되돌리기 쉽다 → ADR 아님

## 6. 경계·후속

| 종류(형제\|발견) | 저장소/rig | admission 클래스 | 분할 근거 | 선행(blocked_by) | Bead ID |
|---|---|---|---|---|---|
| 형제 | dotfiles | user_request | 다른 저장소 — 교차 저장소 quick_fix(스펙 없음, Bead 본문이 산출물; 이 Bead 배포가 선행이라 `blocks`). 내용: herdr `config.toml`의 `[ui]`에 `sidebar_toggle_rows = 2`와 설명 주석(포크 빌드만 아는 키, 숫자를 올리면 버튼이 커지고 에이전트 목록이 그만큼 줄어듦)을 더하고, 설정 설치·`herdr server reload-config` 뒤 실제 화면에서 펼친 버튼과 접힌 버튼이 2줄로 보이고 눌리는지 확인 | herdr-el6 | dotfiles-eed9x |

비목표: 사이드바를 숨기는 `hidden` 모드(폭이 0이라 버튼을 그릴 자리가 없다), 사이드바가 없는 한 줄 모바일 화면,
`toggle_sidebar`에 `alt+s` 같은 키를 더하는 일(코드가 아닌 설정 한 줄이고 이 Bead는 정하지 않는다).
