---
scope:
  - src/client/shell.rs
  - src/client/shell/
  - src/config/model.rs
  - FORK.md
---

# 사이드바 에이전트 목록에서 Worker 창을 폴더로 접는다 (herdr-7kp)

## 1. 배경과 목표

beads-ui가 여는 Worker 창(세션 레인·방향 문의·세션에서 해결·이어가기·선행 스펙 작성)이 늘면서 사이드바 아래 구역의
에이전트 목록이 길어지고, 접힌 왼쪽 막대(사용자의 평소 화면, `sidebar_start_collapsed = true`)에도 창마다 한 줄씩
쌓인다. 원본 herdr에는 에이전트를 묶는 기능이 없고 원본은 기능 요청을 받지 않아 포크에서 한다.

목표: 설정에 적은 창 표지(pane token)를 단 창을 "폴더" 하나로 접는다. 접힌 폴더는 창 하나마다 상태 기호 하나를 늘어놓아
몇 개가 도는지와 답을 기다리는 창이 있는지를 한눈에 보이고, 누르면 사이드바 안에서 그 자리에 펼쳐진다. 설정이 없으면
원본과 똑같이 그리고 똑같이 동작한다(FORK.md 충돌 규칙 4).

사용자 결정(2026-12-05, Telegram Hermes 경유):
- 폴더는 Worker 폴더 하나다. beads-ui 표지 5종(`bdui_session_lane_bead`, `bdui_inquiry_bead`, `bdui_resolve_bead`,
  `bdui_external_resume_bead`, `bdui_spec_authoring_bead`)을 단 창이 들어간다.
- Hermes 중계 창(`hub_relay`)은 폴더를 만들지 않고 밖에 그대로 둔다. Hermes가 넘겨받아 두 표지를 다 단 beads-ui 창도
  Worker 폴더에서 빠져 밖에 보인다.
- 펼치는 곳은 사이드바 안(그 자리에서 ▸/▾)이다.
- 접힌 막대의 폴더는 두 줄 높이로 휴대폰에서도 누르기 쉽게 하고, 이름 첫 글자 같은 머리 글자는 넣지 않는다. 개수 숫자
  대신 창 하나마다 상태 기호 하나를 늘어놓고, 답 기다림 창의 기호는 강조한다. 누르면 사이드바가 펴지며 그 폴더가 열린다.
- 어느 표지도 없는 창(사람이 직접 연 세션 등)은 지금처럼 폴더 밖에 보인다.

비목표:
- 엔드포인트가 둘 이상인 사이드바(저장된 원격 머신), 로컬 스냅샷이 없는 연결 대기 화면, 한 줄 모바일 화면의 전환 목록 — 원본 그대로 둔다.
  사용자는 로컬 엔드포인트 하나를 쓰고, 세로 휴대폰(약 81칸)도 `mobile_width_threshold = 64`보다 넓어 데스크톱 화면을 쓴다.
- 키보드 에이전트 이동 순서 변경, 폴더 열림 상태의 저장(재시작 뒤에도 유지).
- 운영 설정에서 켜기 — dotfiles 형제 Bead(§7).

## 2. 검증된 전제

기준 커밋 `f19721762c7801f238970856f0db2c4c9d7e5846`.

- 창 표지는 herdr 창의 metadata token이다. session-hub는 `@name` 표지를 `@` 없는 token `name`으로 `pane.report_metadata`에 쓴다 — dotfiles `src/shell/lib/session_hub/herdr.py:23-26`, `herdr.py:372-381`
- 서버는 창의 token을 거르지 않고 전부 화면용 스냅샷 에이전트에 싣는다. 클라이언트 에이전트 줄은 이 token을 이미 읽는다 — src/app/creation.rs:361, src/metadata_tokens.rs:84-89, src/server/client_shell.rs:151-176, src/client/shell/agent_sidebar.rs:286
- 실제 서버에서 Hermes 중계 창은 `hub_relay=hermes`, 선행 스펙 작성 창은 `bdui_spec_authoring_bead=<Bead>`를 달고 있고 답 기다림 창의 `agent_status`는 `blocked`다 — `herdr agent list`(2026-12-05)
- Hermes가 beads-ui 창을 넘겨받으면(adopt) 그 창에 `hub_relay` 표지가 더해진다. 그래서 두 표지를 다 단 창이 생긴다 — dotfiles `src/shell/lib/session_hub/relay.py:17-23`, `relay.py:572`
- beads-ui 창 표지는 5종이다. `bdui_spec_authoring_bead`는 session-hub의 넘겨받기 기본 목록에 없다 — beads-ui `server/worker/tmux-launcher.js:32-60`, dotfiles `src/shell/lib/session_hub/env.py:58-59`
- 엔드포인트가 하나면 사이드바는 `sidebar.rs`의 접힌·펼친 함수가 그리고, 둘 이상이면 `endpoint_sidebar`가 그린다. 엔드포인트를 쓸 수 없을 때의 연결 대기 화면은 로컬 스냅샷이 있으면 `render_sidebar`, 없으면 `endpoint_sidebar`의 펼친 함수를 부른다 — src/client/shell/render.rs:270-310, src/client/shell/composition.rs:81-99
- 펼친 사이드바의 에이전트 목록은 `render_agent_panel`이 그리며, 줄 모음과 줄 높이·그리기 함수를 받는 일반 목록 렌더러(`render_agent_list`)로 스크롤·스크롤바·클릭 영역을 처리한다. 목록 시작 위치 `agent_scroll`은 위에서부터의 줄 번호다 — src/client/shell/agent_sidebar.rs:52-88, src/client/shell/agent_sidebar.rs:154-235, src/client/shell/scroll.rs:5-30
- 에이전트 줄 순서는 `ordered_agent_pane_ids`가 정한다. agent view가 켜져 있으면(`agent_view_label`이 있으면) 서버가 준 순서와 거르기를 그대로 쓴다 — src/client/shell/agent_sidebar.rs:20-50
- 접힌 막대는 에이전트마다 한 줄에 `전체 순서 번호+상태 기호`를 그리고, 그 줄을 누르면 그 창으로 초점이 간다 — src/client/shell/sidebar.rs:136-178, src/client/shell/mouse.rs:2148-2161
- 접힌 막대와 펼친 사이드바의 아래 구역은 herdr-el6의 `fork_sidebar_toggle::reserve`가 버튼 줄을 뗀 나머지다. 접힌 막대는 버튼 줄이 0이면 원본 `»` 버튼 자리로 맨 아래 1줄을 더 떼어 낸 `detail_content`에 에이전트 줄을 그린다 — src/client/shell/sidebar.rs:60, src/client/shell/sidebar.rs:124-135, src/client/shell/sidebar.rs:223
- 펼친 사이드바 렌더 함수 `render_sidebar`는 `ClientShellState`가 아니라 화면 상태 묶음 `ShellRenderState`(worktree 묶음 접힘 집합 `collapsed_groups` 등)를 받고, 이 묶음은 `composition.rs`의 일반 화면과 연결 대기 화면 두 곳에서 만든다 — src/client/shell/sidebar.rs:206-213, src/client/shell/render.rs:232-251, src/client/shell/composition.rs:57, src/client/shell/composition.rs:213
- 에이전트 구역은 맨 위 구분선 한 줄, ` agents` 줄 한 줄, 빈 줄 한 줄 뒤(구역 머리 3줄)에서 목록 본문이 시작하고, 목록 렌더러는 받은 구역에서 늘 3줄을 떼고 본문을 잡는다 — src/client/shell/agent_sidebar.rs:90-171
- 에이전트 목록에는 에이전트로 등록된 창만 들어간다 — src/app/agents.rs:375-380
- `mobile_width_threshold` 기본은 64다 — src/config/model.rs:977
- 설정 구역이 틀리면 실행 중 재적재는 그 구역의 이전 값을 유지하고 진단을 남기며, 기동 때 파싱 실패는 기본값으로 시작한다 — src/config/io.rs:172-179, src/config/io.rs:338-345
- 키보드 `focus_agent`(번호로 이동)와 이전·다음 에이전트 이동은 `ordered_agent_pane_ids` 전체 순서를 쓴다. 다음 창이 화면의 에이전트 클릭 영역에 없으면 `agent_scroll`을 그 창의 순서 번호로 맞춘다 — src/client/shell/actions.rs:893-931
- 사이드바 접기·펴기 클릭은 접힘 상태를 뒤집고 수동 표시·저장·화면 크기 재계산을 한다 — src/client/shell/mouse.rs:1945-1953
- 원본의 접히는 묶음(worktree 묶음)은 ▸/▾ 표시, 접혔을 때 가장 급한 상태 대표, 우선순위 `blocked > done > working > idle > unknown`을 쓴다 — src/client/shell/sidebar.rs:612-669, src/client/shell.rs:205-214
- 상태 기호는 모두 한 칸 글자다(`symbols` 모드: `×` `◐` `✓` `○` `·`). 답 기다림(`blocked`)은 빨강이다 — src/client/shell.rs:180-198, src/client/shell.rs:227-238
- `mouse_capture`가 꺼지면 사이드바 클릭 영역을 비운다 — src/client/shell/render.rs:324-338
- `[ui]` 설정 구조체는 `#[serde(default)]`이고 포크 필드 `sidebar_toggle_rows`가 `pub(crate)`로 있다. `pub(crate)` 필드는 원본 설정 문서 검사가 건너뛴다 — src/config/model.rs:964-968, scripts/config_reference_check.py:35
- 클라이언트 설정은 `[ui]` 값으로 만들고 설정 재적재 때 다시 채운다 — src/client/shell/config.rs:117, src/client/shell/config.rs:346
- 운영 herdr 설정 파일은 dotfiles가 소유한다 — `~/.config/herdr/config.toml` → dotfiles `src/shell/config/herdr/config.toml` 심볼릭 링크

## 3. 설계

### 3.1 설정

`[ui]`에 폴더 목록 `agent_folders`를 더한다. 기본 빈 목록, `pub(crate)` 필드이고 원본 `docs/`에 적지 않는다.

```toml
[[ui.agent_folders]]
label = "worker"
tokens = ["bdui_session_lane_bead", "bdui_inquiry_bead", "bdui_resolve_bead",
          "bdui_external_resume_bead", "bdui_spec_authoring_bead"]
exclude_tokens = ["hub_relay"]
```

- 창이 `tokens` 중 하나라도 달고 있고 `exclude_tokens`는 하나도 달지 않았으면 그 폴더에 속한다. token 이름만 보고 값은 보지 않는다.
- 폴더가 여럿이면 설정 순서상 먼저 맞는 폴더 하나에만 속한다.
- `label`이 비었거나 `tokens`가 빈 항목은 무시한다. 형식이 틀리면 원본의 설정 오류 처리를 따른다(재적재 때는 그 구역 이전 값 유지와 진단, 기동 때는 기본값 — 폴더 없음).
- 설정 재적재에 반영되어 다음 화면부터 적용된다.

결정: 키는 `[ui]`에 둔다 — 폴더는 화면마다의 표시 방식이고 서버가 공유할 사실이 아니다(AGENTS.md 런타임/클라이언트 경계).
결정: token 이름은 herdr 코드에 박지 않고 설정에 둔다 — beads-ui·session-hub의 표지가 바뀌어도 설정 줄만 고친다(대안: Worker 표지 상수; 이유: 표지 소유자가 다른 저장소다).
결정: 폴더 목록(배열)으로 받고 사용자 설정은 폴더 하나만 적는다 — 나중에 폴더를 더할 때 설정 모양이 바뀌지 않는다(대안: 단일 `[ui.agent_folder]` 표; 이유: 같은 코드 경로로 0·1·N개를 다룬다).
결정: 빼는 조건 `exclude_tokens`를 둔다 — Hermes가 넘겨받은 창을 Worker 폴더에서 빼라는 사용자 결정을 설정으로 표현한다(대안: 두 표지 창을 코드가 특별 취급; 이유: 표지 이름을 코드에 박지 않는다).

### 3.2 적용 범위

폴더는 엔드포인트가 하나인 사이드바의 두 그리기 함수(펼친 사이드바, 접힌 막대)에만 적용한다. 다음 경우에는 원본 그대로다.

- 설정의 유효 폴더가 0개.
- agent view가 켜져 있음(`agent_view_label`이 있음) — 서버 쪽 소유자가 정한 거르기·순서를 존중한다.
- 엔드포인트 둘 이상, 로컬 스냅샷이 없는 연결 대기 화면(둘 다 `endpoint_sidebar`가 그린다), 한 줄 모바일 화면(비목표).

로컬 스냅샷이 있는 연결 대기 화면은 같은 `render_sidebar`로 그리므로 폴더가 똑같이 적용된다(composition.rs:81-89).

폴더에 속한 창이 하나도 없으면 그 폴더는 그리지 않는다.

### 3.3 펼친 사이드바

폴더 머리들(설정 순서)을 원본 목록 본문의 첫 줄(구역 머리 3줄 — 구분선·` agents` 줄·빈 줄 — 바로 아래)부터 고정한다. 원본의 빈 줄은 그대로 둔다. 폴더 머리는 스크롤되지
않는다. 머리 바로 아래(빈 줄 없이)부터 남는 높이가 스크롤 목록 본문이고, 스크롤바와 목록 클릭 영역도 그 본문 안에서만 생긴다. 스크롤 목록은
`열린 폴더의 창들(폴더 순서) → 폴더 밖 창들` 차례다. 폴더 밖 창은 원본 순서(`spaces`/`priority`)와 원본 줄 모양 그대로다.
목록 본문 높이가 폴더 머리에 모자라면 폴더 머리가 먼저 자리를 잡고(폴더마다 두 줄, 남은 줄이 한 줄이면 첫 줄만),
스크롤 목록 본문은 남는 높이만큼만 생긴다.
예: 원본 목록 렌더러가 받은 구역에서 늘 3줄을 떼므로, 구역 머리를 원래 구역에 그린 뒤 구역의 위쪽을 폴더 머리 줄 수만큼
내린 구역으로 렌더러를 부르면 렌더러를 고치지 않고 스크롤 본문이 머리 아래에서 시작한다.

폴더 머리는 두 줄이다.
- 첫 줄: ` ▸ worker`(열리면 `▾`). 폴더 안에 답 기다림 창이 있으면 이 줄 글자를 `blocked` 색·굵게 그린다.
- 둘째 줄: 2칸 들여 쓴 상태 기호 줄. 창 하나마다 기호 하나, 기호 사이 빈칸 없음.

기호 순서와 넘침:
- 상태 우선순위(답 기다림 먼저) 내림차순, 같으면 원본 순서.
- 답 기다림 창의 기호는 굵게(원래 색인 빨강) 그린다.
- 줄에 들어갈 칸 수 C보다 창이 많으면 앞의 C−1개를 그리고 마지막 칸에 `+`를 그린다. 우선순위 순이라 답 기다림 기호가 먼저 보인다.

폴더가 열려 있으면 스크롤 목록 맨 앞에 속한 창들이 원본 순서로, 원본 줄 모양(`[ui.sidebar.agents] rows`)으로 2칸 들여 쓴 채
나오고, 그 뒤에 폴더 밖 창들이 이어진다. 줄 사이 간격(`row_gap`)은 원본 규칙을 따른다. 목록 스크롤·스크롤바는 원본 목록
렌더러를 그대로 쓴다.

화면 예(폭 26, 열림 전, Worker 창 4개 중 1개 답 기다림):

```
─────────────────────────
 agents          grouped

 ▸ worker
   ×◐◐✓
 ◐ herdr · main
   claude · working
```

클릭:
- 머리 두 줄 어디를 눌러도 그 폴더가 열리고 닫힌다. 열 때는 스크롤 목록을 맨 위(`agent_scroll = 0`)로 맞춰, 목록을 내려 둔 상태에서도 열린 창 줄이 머리 바로 아래 보이게 한다.
- 열린 폴더 안의 창 줄을 누르면 원본 에이전트 줄처럼 그 창으로 초점이 간다.

초점: 초점 창이 닫힌 폴더 안에 있으면 그 폴더 머리 두 줄에 원본의 초점 줄 배경(`active_row_bg`)을 칠한다.
열린 폴더 안이면 그 창 줄이 원본처럼 표시된다.

열림 상태는 화면(클라이언트) 메모리에만 두고 폴더 `label`로 구분한다. 처음에는 모두 닫혀 있고, 화면을 다시 띄우면 닫힌다.

결정: 열림 상태는 저장하지 않는다 — 원본 설정 저장 형식(`preferences`)을 고치지 않는다(대안: worktree 묶음처럼 저장; 이유: 원본 파일 면적과 저장 형식 호환 부담).
결정: 폴더 머리는 목록 본문 맨 위에 고정하고 스크롤되지 않는다 — 창이 많아 스크롤해도 폴더가 늘 보인다(대안: 목록 끝 또는 목록 첫 항목으로 함께 스크롤; 이유: 사용자 수정 요청 "Worker 폴더는 맨 위에 고정", 2026-12-05).

### 3.4 접힌 막대

접힌 막대에서 원본이 에이전트 줄을 그리는 영역(`detail_content` — herdr-el6 버튼 줄을 뗀 나머지이고, 버튼 줄이 0이면 원본 `»` 자리 1줄도 뺀 영역)에서 폴더마다 두 줄 덩어리를 맨 위(작업공간 목록과의 구분선 바로
아래)에 고정하고, 그 아래 남는 줄에 폴더 밖 창을 원본처럼 한 줄씩 그린다. 줄이 모자라면 폴더 덩어리가 먼저 자리를 잡고,
폴더 밖 창 줄이 아래쪽에서 잘린다. 한 줄밖에 남지 않으면 그 폴더 덩어리는 한 줄이다.

결정: 접힌 막대의 덩어리도 맨 위에 둔다 — 펼친 사이드바와 같은 자리라 접었다 펴도 폴더 위치가 같다(대안: 버튼 바로 위; 이유: 사용자 선택, 2026-12-05).

폴더 덩어리:
- 머리 글자·숫자 없이 상태 기호만 늘어놓는다. 칸 수 C = 덩어리 줄 수 × 내용 폭(기본 2 × 3 = 6).
- 순서·강조·넘침(`+`)은 §3.3과 같다. 첫 줄을 채운 뒤 둘째 줄로 이어진다.
- 초점 창이 폴더 안이면 덩어리 전체에 `active_row_bg`를 칠한다.

폴더 밖 창 줄의 번호는 원본처럼 전체 순서(`ordered_agent_pane_ids`)의 번호를 유지한다. 폴더 안 창을 건너뛰어 번호가
비어도 다시 매기지 않는다 — 번호가 `focus_agent` 키 번호와 어긋나지 않게 한다.

화면 예(막대 폭 4, Worker 창 4개 중 1개 답 기다림, herdr-el6 버튼 2줄):

```
───│
×◐◐│
✓  │
3 ◐│
 » │
 » │
```

클릭: 덩어리 어디를 눌러도 사이드바 접기·펴기 버튼을 누른 것과 같은 일(펴기, 수동 표시, 저장, 화면 크기 재계산)이 일어나고,
그 폴더가 열린 상태가 되며, 스크롤 목록이 맨 위로 맞춰져 고정된 머리 바로 아래에 열린 창 줄이 보인다.

### 3.5 키보드

`focus_agent`와 이전·다음 에이전트 이동은 원본 그대로 폴더 안 창까지 전체 순서로 거친다. 접힌 폴더 안 창으로 옮겨도
창 초점은 옮겨지고 폴더 머리가 초점 배경을 받는다.

결정: 키보드 이동 코드는 고치지 않는다 — Hermes·Worker 창에 키보드로 계속 닿고 원본 파일 면적이 늘지 않는다
(대안: 보이는 줄만 거치기). 이 때문에 원본의 "보이지 않으면 스크롤" 계산(창 순서 번호를 줄 번호로 씀)은 폴더가 있으면
정확히 그 줄을 맞추지 않을 수 있다. 창 초점에는 영향이 없다.

### 3.6 코드 배치

본문은 새 파일(예: `src/client/shell/fork_agent_folders.rs`)에 둔다. 소속 판정, 목록 항목 만들기, 머리·덩어리 그리기, 클릭 처리,
그 테스트가 여기 있다. 원본 파일에 더하는 것(예상):

- `src/config/model.rs`: 필드와 기본값, 폴더 항목 구조체(구조체는 포크 파일에 둘 수 있으면 그쪽).
- `src/client/shell/state.rs`·`config.rs`: 클라이언트 설정 필드와 생성·재적재 반영, 클릭 영역 필드, 열린 폴더 집합 필드.
- `src/client/shell/render.rs`: 화면 상태 묶음 `ShellRenderState`에 열린 폴더 집합 참조 필드 한 줄(`collapsed_groups`와 같은 꼴), `mouse_capture`가 꺼질 때 폴더 클릭 영역을 비우는 한 줄.
- `src/client/shell/composition.rs`: `ShellRenderState`를 만드는 두 곳(일반 화면·연결 대기 화면)에 그 필드를 넘기는 각 한 줄.
- `src/client/shell.rs`: `mod` 한 줄.
- `src/client/shell/sidebar.rs`: 펼친 사이드바의 `render_agent_panel` 호출과 접힌 막대의 에이전트 줄 반복 앞에 폴더 경로로
  넘기는 몇 줄.
- `src/client/shell/mouse.rs`: 왼쪽 클릭에서 에이전트 줄보다 먼저 폴더 클릭을 처리하는 한 줄.
- `src/client/shell/tests/mod.rs`: 포크 테스트 모듈 등록이 필요하면 한 줄.

`endpoint_sidebar.rs`·`endpoint_agents.rs`·`mobile.rs`·`actions.rs`·`agent_sidebar.rs`와 원본 테스트는 고치지 않는다. 기존 줄은 고치지 않고
새 줄만 더한다. `FORK.md` "포크 변경 목록"에 한 줄을 더한다.

성능: 화면마다 에이전트 수 × 폴더 token 수만큼 token 이름을 비교한다. 에이전트 수에 비례하는 그리기 경로에 일을 더하므로
판정은 새 메모리 할당 없이 스냅샷의 token 목록을 읽기만 하고, 검증에서 렌더 확장성을 잰다(§4).

## 4. 테스트와 검증

새 포크 모듈의 테스트로 더하고 원본 테스트는 고치지 않는다. 화면을 합성하고 마우스 입력을 넣는 기존 클라이언트 테스트
방식을 쓰며 PTY가 필요 없다. 아래 새 테스트는 구현 전에는 폴더 설정 키와 폴더 렌더가 없어 실패한다.

- 보존: 폴더 설정이 없으면 펼친 사이드바·접힌 막대의 글자, 에이전트 클릭 영역이 원본과 같다.
- 소속 판정: `tokens` 하나라도 있으면 속함, `exclude_tokens`가 있으면 빠짐, 두 폴더에 맞으면 앞 폴더, 빈 `label`·빈 `tokens` 무시.
- 펼친 사이드바: 구역 머리 3줄(구분선·` agents`·빈 줄) 바로 아래에 닫힌 머리 두 줄(`▸ worker`와 기호 줄), 그 아래 폴더 밖 창 줄. 폴더 안 창 줄과 클릭 영역은 없음.
- 고정: 폴더 밖 창이 넘쳐 스크롤해도 머리 두 줄은 같은 자리에 남고, 스크롤바·목록 클릭 영역은 머리 아래에서 시작한다. 본문이 머리보다 낮으면 머리가 먼저 자리를 잡는다.
- 기호 줄: 답 기다림이 맨 앞·굵게, 칸보다 많으면 C−1개와 `+`, 답 기다림 창이 있으면 머리 첫 줄이 `blocked` 색·굵게.
- 머리 클릭: 첫 줄·둘째 줄 어느 쪽을 눌러도 열리고 다시 누르면 닫힌다. 열리면 `▾`와, 스크롤 목록 맨 앞에 폴더 밖 창보다 먼저 들여 쓴 창 줄이 생기고 그 줄 클릭이 그 창 초점 요청을 보낸다. 목록을 내려 둔 상태(`agent_scroll > 0`)에서 열어도 스크롤이 맨 위로 맞춰져 열린 창 줄이 보인다.
- 초점: 초점 창이 닫힌 폴더 안이면 머리 두 줄에 초점 배경.
- 접힌 막대: 폴더 덩어리가 구분선 바로 아래 두 줄, 그 아래 폴더 밖 창 줄, 머리 글자 없음, 6개 넘으면 5개와 `+`, 폴더 밖 창 번호는 전체 순서 번호 유지, 줄이 모자라면 폴더 밖 창 줄이 아래에서 잘림.
- 접힌 막대 클릭: 덩어리를 누르면 사이드바가 펴지고(수동 표시) 다음 화면에서 그 폴더가 열려 있으며 스크롤 목록이 맨 위다.
- 줄 부족: 접힌 막대의 `detail_content`가 1줄이면 덩어리 1줄, 0줄이면 덩어리 없음.
- 접힌 막대 버튼 줄 0: `sidebar_toggle_rows = 0`에서 폴더 덩어리와 폴더 밖 창 줄이 원본 `»` 버튼 줄을 덮지 않는다.
- agent view가 켜져 있으면 폴더 없음(원본 목록). 엔드포인트 둘 이상이면 원본 목록.
- 로컬 스냅샷이 있는 연결 대기 화면에서도 폴더 머리가 그려지고 열린 상태가 반영된다(열린 폴더 집합이 두 `ShellRenderState` 생성 자리 모두로 전달됨).
- 빈 폴더는 그리지 않음. 설정 재적재로 폴더를 더하고 빼면 다음 화면에 반영.
- `mouse_capture`가 꺼지면 폴더 클릭 영역이 비어 있음.
- herdr-el6 공존: `sidebar_toggle_rows = 2`와 함께 켜면 폴더 줄·목록과 버튼 줄이 겹치지 않는다.
- 설정 파싱: 기본 빈 목록, 적은 값 읽기.

검증 묶음:
1. `repo-ops/script/verify`(`just lint`와 `live_handoff`를 뺀 nextest, 유지보수 스크립트 테스트).
2. `just bench-render-scale`을 기준 커밋과 후보에서 돌려 1개와 15개 이상 창의 결과 차이를 보고한다. 이 측정이 클라이언트
   사이드바 경로를 거치지 않으면 그 사실을 보고하고, 대신 판정 함수가 할당하지 않음을 코드 리뷰로 확인한다.
3. 착지 전 격리 세션 시험(FORK.md "빌드 도구"의 방식): `HERDR_*` 환경을 지우고 폴더 설정을 적은 임시 설정
   (`HERDR_CONFIG_PATH`)으로 릴리스 빌드의 이름 있는 세션을 herdr 창에 띄운다. 그 세션 안에서 창 몇 개를 `herdr pane report-agent`로
   에이전트로 등록하고 상태(`working`·`blocked`)를 정한 뒤 `herdr pane report-metadata`로 token(`bdui_session_lane_bead`, `hub_relay`)을 달고, 펼친 사이드바와 접힌 막대의 화면을 읽어 폴더 머리·기호 줄·
   폴더 밖 창이 위 규칙대로 보이는지 본다. 클릭은 SGR 마우스 입력을 보내 확인하고, 보낼 수 없으면 단위 테스트를 클릭
   증거로 삼고 그 사실을 보고한다. 창 폭을 약 80칸으로 줄여서도 한 번 본다. 시험 세션은 끝나면 멈추고 그 세션 폴더를 지운다.
4. 착지 뒤 `repo-ops/script/deploy` 결과에서 설치·되읽기와 무중단 교체 결과를 기록한다.
5. 운영 설정에서 켜고 실제 화면(Mac과 휴대폰)에서 확인하는 일은 §7의 dotfiles 형제 Bead가 한다.

## 5. 착지 뒤 확인

1. 착지 SHA를 `repo-ops/script/deploy`가 릴리스 빌드·설치·되읽기하고 기본 세션 서버를 무중단 교체한다(워크플로 착지가 자동 실행).
   확인: 배포 출력의 설치 바이트 비교와 교체 결과 줄. 교체가 경고로 끝나면 `fork/handoff-server --yes`로 다시 한다.
2. 설정 키가 없으므로 이 단계까지 화면은 원본과 같다. 운영 설정에서 켜고 실제 화면을 보는 일은 dotfiles 형제 Bead(§7)가 한다.

중단되면 1번의 배포 출력부터 다시 본다.

## 6. 결정 (ADR 후보)

- 에이전트 폴더 소속을 포크 클라이언트 설정 `[ui] agent_folders`의 token 조건으로 소유 — 키를 지우면 원본 목록으로 돌아가 되돌리기 쉽다 → ADR 아님

## 7. 경계·후속

| 종류(형제\|발견) | 저장소/rig | admission 클래스 | 분할 근거 | 선행(blocked_by) | Bead ID |
|---|---|---|---|---|---|
| 형제 | dotfiles | user_request | 다른 저장소 — 교차 저장소 quick_fix(스펙 없음, Bead 본문이 산출물; 이 Bead 배포가 선행이라 `blocks`). 내용: herdr `config.toml`에 §3.1의 Worker 폴더 한 개(`label = "worker"`, beads-ui 표지 5종, `exclude_tokens = ["hub_relay"]`)와 설명 주석(포크 빌드만 아는 키, 표지 소유자, 지우면 원본 목록)을 더하고, 설정 설치·`herdr server reload-config` 뒤 실제 화면에서 접힌 막대 두 줄 기호 덩어리와 펼친 사이드바 폴더 머리, 누르면 펴지며 열리는 동작, Hermes 중계 창이 밖에 보이는 것을 확인 | herdr-7kp | dotfiles-mbj4t |
