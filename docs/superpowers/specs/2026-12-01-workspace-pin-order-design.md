---
scope:
  - src/server/headless.rs
  - src/app/
  - src/config/model.rs
  - src/workspace.rs
  - FORK.md
---

# 작업공간 고정·이름순 정렬을 포크 서버가 지킨다 (herdr-bay)

## 1. 배경과 목표

dotfiles에는 herdr 포크가 없던 때 만든 임시 스크립트들이 있다. 그중 작업공간(사이드바의 space) 순서는
`herdr-server-watch`가 1분 주기로 "session-hub 표시가 붙은 space를 맨 위, 나머지는 이름순"으로 되돌리고,
session-hub는 창을 열 때 hub space가 맨 위가 아니면 맨 위로 옮긴다. 이 정렬은 지금 고장 나 있다. hub 표시는
작업공간 메타데이터 토큰인데, herdr는 서버 복원(재시작·무중단 교체) 때 이 토큰을 비운다. 표시가 사라지면
이름순만 남아 `herdr`가 `hub` 위로 올라간다.

목표: 설정으로 고른 작업공간을 맨 위에 고정하고 나머지를 이름순으로 두는 일을 포크 서버가 직접, 상태가
바뀌는 즉시 지킨다. 토큰에 기대지 않고 이름으로 고르므로 복원 뒤에도 유지된다. 설정 키가 없으면 원본과
똑같이 동작한다(FORK.md 충돌 규칙 4).

같은 요청에서 정한 범위(사용자 결정, 2026-12-01):
- 포크로 옮기는 것은 이 정렬 하나다. 탭 저장소별 모으기(`herdr-repo-tabs`)와 급한 창 이동(`herdr-urgent-jump`)은
  쓰지 않아 dotfiles에서 지운다. yazi 탭(`herdr-files-tab`)은 dotfiles에 그대로 두고, 필요해지면 그때 옮긴다.
- 정렬은 강제한다: 정책이 정한 순서를 어기는 이동(끌어 옮기기 포함)은 다음 정렬 시점에 되돌아간다. 지금 1분 주기
  동작과 같고 지연만 없어진다. 정책이 순서를 정하지 않는 자리(같은 이름끼리, `manual`의 비고정 작업공간)의 이동은 유지된다.
- dotfiles의 이전 스펙 `docs/superpowers/specs/2026-11-27-herdr-screen-features-design.md`(dotfiles 저장소)의
  "포크하지 않는다" 결정은 이 정렬에 한해 뒤집는다. 당시에는 포크가 없었다.

## 2. 검증된 전제

- dotfiles의 현재 정렬: 감시 job이 60초 주기로 돌며 표시 토큰이 있는 작업공간을 맨 앞, 나머지를 대소문자 무시 이름순(안정 정렬)으로 `workspace.move`한다 — dotfiles `src/shell/bin/herdr-server-watch:201-223`, dotfiles `src/shell/projectmgr/services/herdr-server-watch.toml:23`
- session-hub는 hub 작업공간을 표시→이름 순으로 찾고, 찾은 것이 첫 번째가 아닐 때와 새로 만들었을 때만 맨 앞으로 옮긴다 — dotfiles `src/shell/lib/session_hub/herdr.py:416-451`
- 작업공간 순서는 서버 상태 `AppState.workspaces`의 Vec 순서이고, 그 순서로 저장·복원되며 클라이언트 스냅샷도 그 순서로 만든다 — src/app/state.rs:796, src/persist/snapshot.rs:263-285, src/persist/restore.rs:279-312, src/server/client_shell.rs:58-61
- 새 작업공간은 맨 끝에 붙는다 — src/app/creation.rs:148
- `move_workspace_block`은 활성·선택 작업공간을 id로 다시 찾지만, 넘긴 id마다 목록을 훑어 전체 순열에는 O(n²)이다 — src/app/actions.rs:507-569
- API의 블록 이동은 바뀌었을 때만 `WorkspaceReordered` 이벤트를 내고, 이벤트에 `WorkspaceInfo` 목록을 싣는다 — src/app/api/workspaces.rs:223-236
- `WorkspaceInfo`를 만들 때 이름은 실행 중 폴더를 쓰며, 이는 OSC 7 보고 폴더 잠금이나 프로세스 폴더 조회를 거칠 수 있다 — src/app/creation.rs:388-411, src/pane.rs:3806-3818
- 작업공간 토큰은 복원 때 빈 값으로 만들어진다 — src/persist/restore.rs:428
- `workspace.list`의 이름은 `custom_name`이 있으면 그것이고, 없으면 첫 탭 루트 창의 실행 중 폴더에서 자동으로 만든다 — src/workspace.rs:180, src/workspace.rs:1049
- `display_name_from_terminals`는 `custom_name`, 없으면 저장된 터미널 폴더가 캐시 기준 폴더와 같을 때 캐시된 자동 이름, 다르면 그 폴더의 대체 이름을 쓴다. 입출력이 없다 — src/workspace.rs:1031-1068
- 캐시된 자동 이름은 git 갱신 결과로만 바뀌고, git 갱신은 연결된 클라이언트나 명시적 수요가 있을 때 돈다 — src/app/actions.rs:1357-1371, src/server/headless.rs:940-944, src/app/git_refresh.rs:177-193
- 저장된 터미널 폴더 `TerminalState.cwd`는 OSC 7 보고 때 바뀐다 — src/app/actions.rs:1636-1639
- 대체 이름 `fallback_label_from_cwd`는 홈이면 `~`, 아니면 마지막 폴더 이름, 그것도 없으면 경로 문자열이다. 파일 입출력이 없다 — src/workspace/git/discovery.rs:30-42
- 서버 루프 한 회차는 내부 이벤트 → API 요청 → 초점 이벤트 동기화·세션 저장 예약 → 새 클라이언트 접속 → 클라이언트 이벤트 → … → 렌더 순으로 돈다 — src/server/headless.rs:466-500, src/server/headless.rs:543
- 서버 앱은 처음 시작(`App::new`)과 무중단 교체(`App::new_from_handoff`) 두 경로로 만들어진다 — src/app/mod.rs:378, src/app/mod.rs:692
- 작업공간 인덱스를 들고 있는 런타임 상태: `App.last_focus`(인덱스, 창 id), 임시로 겹쳐 띄운 창의 `OverlayPaneState.ws_idx` — src/app/mod.rs:64-69, src/app/mod.rs:113
- 초점 이벤트 동기화는 `last_focus`와 현재 초점을 비교해 이벤트를 낸다. 겹친 창을 닫을 때 `ws_idx`로 원래 탭을 복원한다 — src/app/api.rs:878-910, src/app/api.rs:501-537
- 세션 저장 예약은 앱 정책이 저장을 허용할 때만 생긴다(`AppPolicy::TEST`는 끔) — src/app/mod.rs:88-94, src/app/session.rs:14-25
- 포크의 `[session]` 설정 키 선례: `pub(crate)` 필드와 기본값, 재적재 반영 — src/config/model.rs:277, src/app/mod.rs:925
- `pub(crate)` 설정 필드는 원본 설정 문서 검사가 건너뛴다(`pub name:` 필드만 읽음) — scripts/config_reference_check.py:35
- 클라이언트는 링크된 worktree 작업공간을 부모 아래 묶어 묶음을 첫 구성원 자리에 그리고, 부모 행을 먼저 보이며, 접힌 묶음에서는 초점 없는 자식을 숨긴다 — src/client/shell/sidebar.rs:458-554
- 사이드바에서 끌어 옮기면 `workspace.move`/`workspace.move_block`을 보낸다 — src/client/shell/mouse.rs:587
- 에이전트 목록은 작업공간 순서대로 모이고, 별도 에이전트 보기가 꺼진 `agent_panel_sort = "spaces"`에서는 클라이언트가 다시 정렬하지 않는다 — src/app/agents.rs:23-36, src/client/shell/agent_sidebar.rs:20-47
- 포크 배포는 설치·되읽기 뒤 기본 서버를 무중단 교체하고, 교체가 실패하면 경고만 남기고 성공으로 끝난다 — repo-ops/script/deploy:125-154
- 원본 문서 검사는 웹사이트 문서 폴더만 본다(`docs/superpowers/`는 검사 밖) — scripts/docs_translation_parity.py:39

## 3. 설계

### 3.1 설정

`[session]`에 두 키를 더한다. 둘 다 `pub(crate)`이고 원본 `docs/`에 적지 않는다.

- `pinned_workspaces`: 맨 위에 고정할 작업공간 이름 목록. 기본 빈 목록.
- `workspace_order`: 고정 목록 밖 작업공간의 순서. `"manual"`(기본, 정렬하지 않음) 또는 `"name"`.

결정: 순서 정책은 서버 상태이므로 `[ui]`가 아닌 `[session]`에 둔다 — 순서는 서버가 저장·복원하고 모든 클라이언트가 공유한다(AGENTS.md 런타임/클라이언트 경계).

두 키가 모두 기본값이면 정렬 기능은 아무 일도 하지 않는다(원본 동작). `pinned_workspaces`만 있고 `workspace_order = "manual"`이면
고정 목록만 맨 위로 올리고 나머지는 지금 순서를 지킨다.

### 3.2 정렬 규칙

원하는 순서는 지금 순서에 대한 안정 정렬로 정한다.

1. 고정 목록에 이름이 맞는 작업공간이 `pinned_workspaces`에 적힌 순서대로 맨 위에 온다. 이름이 같은 작업공간이
   여럿이면 지금 순서를 지킨다. 목록에 있지만 없는 이름은 무시한다.
2. 나머지는 `workspace_order = "name"`이면 이름을 대소문자 구분 없이 비교한 순서, `"manual"`이면 지금 순서다.
   이름이 같으면 지금 순서를 지킨다.

결정: 링크된 worktree 작업공간도 다른 작업공간처럼 자기 이름으로 정렬하고 부모 곁으로 따로 모으지 않는다 — 지금 dotfiles 스크립트와 같은 동작이다(대안: 부모 기준 묶음 정렬; 새 규칙과 고정·manual 조합의 경계가 늘어 뺐다).
사이드바는 묶음을 첫 구성원 자리에 부모 행부터 그리므로, 묶음은 부모·자식 중 앞선 자리에 보인다. 고정 대상이 링크된 worktree
자식이면 그 묶음 전체가 맨 위 자리에 보이고 그 자식 행은 부모 행 아래에 보인다(접힌 묶음이면 초점이 없을 때 숨는다).
이 경우 "고정 대상 행이 맨 윗줄"은 보장하지 않는다. hub는 worktree 자식이 아니므로 목표에 영향이 없다.

정렬 이름은 입출력 없이 얻는다. 결정: 정렬 이름은 `display_name_from_terminals`와 같은 우선순위를 쓴다 — `custom_name`, 없으면 저장된 터미널 폴더가 캐시 기준 폴더와 같을 때 캐시된 자동 이름, 다르면 그 폴더의 대체 이름(대안: git 갱신 수요를 새로 걸어 화면 이름과 늘 맞춤; hub처럼 이름을 붙인 작업공간에는 필요 없고 원본 git 갱신 경로를 건드려야 해 뺐다).
수용 기준:
- `custom_name`이 있는 작업공간(hub처럼 이름을 붙여 만든 것)의 정렬 이름은 `workspace.list`의 이름과 항상 같다.
- 자동 이름 작업공간은 OSC 7로 새 폴더가 보고되면 git 갱신 없이 그 폴더의 대체 이름으로 정렬된다.
- 셸이 폴더를 보고하지 않거나 git 갱신이 돌지 않는 동안(화면 없는 서버 등)에는 자동 이름 작업공간이 화면 이름과
  다른 자리에 있을 수 있다. 이것은 허용한다.

### 3.3 정렬 적용

정렬 함수 하나를 새 포크 모듈에 두고 세 곳에서 부른다. 함수는 여러 번 불러도 결과가 같다.

1. 서버 앱을 만든 직후 — 처음 시작과 무중단 교체 두 경로 모두. 복원된 순서가 첫 조회·첫 클라이언트 스냅샷 전에 정렬된다.
2. 서버 루프에서 API 요청 처리 직후, 초점 이벤트 동기화·세션 저장 예약 앞. 이번 회차의 API 변경이 정렬된 뒤
   새 클라이언트를 받고 저장을 예약한다.
3. 서버 루프의 렌더 직전. 클라이언트 이벤트(끌어 옮기기 등)와 그 밖의 변경을 렌더 전에 정렬한다.

결정: 만들기·이름 바꾸기·이동 API 처리기마다 부르지 않고 위 세 곳에서만 부른다 — 변경 지점이 흩어져 있어 처리기마다 걸면 원본 파일 접점이 크게 늘어난다(대안: 처리기마다 호출). 그 대가로, 같은 API 요청 묶음 안에서 이미 만들어진 응답(만들기·이름 바꾸기 응답, 같은 묶음의 `workspace.list`)은 정렬 전 순서를 담을 수 있다. 작업공간 id는 안정이고, 다음 묶음부터의 조회는 정렬된 순서다.

함수의 동작:
- 정렬 판단(원하는 순서 계산과 이미 정렬되었는지 확인)은 캐시된 값만 읽는다. 시스템 호출·파일 입출력·터미널 폴더 잠금이
  없고, 작업공간 수 n에 대해 O(n log n) 이하다. 이미 정렬되어 있으면 아무것도 바꾸지 않고 이벤트·저장 예약·렌더 요청을 내지 않는다.
  이미 정렬된 경우의 확인은 할당 없이 하는 것을 권한다.
- 순서를 바꿀 때는 포크 모듈이 작업공간 목록을 한 번 안정 정렬한다. `move_workspace_block`(O(n²))은 쓰지 않는다.
  정렬 전 작업공간 id를 기준으로 작업공간 인덱스를 들고 있는 상태를 모두 새 위치로 옮긴다: 활성·선택 작업공간,
  `App.last_focus`, 겹친 창의 `ws_idx`. 그래서 순서만 바뀔 때는 초점 이벤트가 생기지 않고, 같은 회차의 실제 초점 이동은
  그대로 보고되며, 겹친 창을 닫으면 원래 작업공간의 탭이 복원된다.
- 순서가 실제로 바뀐 경우에만 API 블록 이동과 같은 형식의 `WorkspaceReordered` 이벤트를 만들어 낸다. 이벤트에 실을
  `WorkspaceInfo` 목록을 만드는 비용(실행 중 폴더 조회 포함)은 이 경우에만 든다. 그리고 세션을 변경 표시하고 저장을
  예약하며, 렌더를 요청해 연결된 모든 클라이언트가 새 순서를 받게 한다.
- 정렬 판단에 쓰이는 입력은 내부에서 유효한 순열로만 만들므로 거절될 경로가 없다.
- 설정 재적재는 다음 호출부터 반영된다. 두 키를 기본값으로 되돌리면 그 순간의 순서에서 멈춘다.

성능: 이 함수는 서버 루프 회차마다 두 번 돌지만, 창 수에 비례하는 렌더·레이아웃 루프 안이 아니고 위 비용 경계를 지킨다.
렌더 확장성 측정(`just bench-render-scale`)은 필수가 아니다.

에이전트 목록: 별도 에이전트 보기가 꺼진 `agent_panel_sort = "spaces"`에서 에이전트는 작업공간 순서대로 보이므로, hub
작업공간이 맨 위면 hub의 에이전트도 맨 위에 온다. 별도 보기가 켜져 있으면 그 보기의 필터와 순서를 따른다. 에이전트 쪽에는 손대지 않는다.

### 3.4 코드 배치

본문은 새 파일 하나(예: `src/app/fork_workspace_order.rs`)에 두고, 원본 파일에는 다음만 더한다.

- `src/config/model.rs`: 두 필드와 기본값.
- `src/app/mod.rs`: 설정값 보관 필드, 초기화, 재적재 반영, `mod` 줄, 두 생성 경로 끝의 호출.
- `src/server/headless.rs`: 루프의 호출 두 줄.

`FORK.md` "포크 변경 목록"에 한 줄을 더한다. `docs/superpowers/`를 포크 전용으로 두는 `FORK.md` 예외와 이를 추적하게 하는
`.gitignore` 두 줄은 선행 Bead herdr-fcv가 한다(`blocks`, 사용자 결정).

## 4. 테스트와 검증

`AppState::test_new()`·`Workspace::test_new()`와 `App::new(... AppPolicy::TEST ...)`로, PTY 없이 새 테스트만 더한다.
원본 테스트는 고치지 않는다.

- 기본 설정에서는 순서가 바뀌지 않는다(원본 동작).
- 고정 + 이름순: 고정 목록 순서 → 나머지 이름순(대소문자 무시), 같은 이름은 지금 순서.
- 고정만(`manual`): 고정 목록만 위로 오르고 나머지는 지금 순서.
- 없는 고정 이름은 무시하고, 같은 이름 둘은 지금 순서를 지킨다.
- 정책을 어기는 이동은 다음 호출에 되돌아가고, 같은 이름끼리의 이동과 `manual` 비고정 작업공간의 이동은 유지된다.
- 이미 정렬된 상태에서는 이벤트가 나오지 않는다.
- 순서가 바뀌면 `WorkspaceReordered` 이벤트가 한 번 나오고, 활성·선택 작업공간 id가 유지되며, 순서 변경만으로는 초점
  이동 이벤트가 생기지 않는다. 같은 회차에 실제 초점을 옮기면 그 이벤트는 나온다.
- 겹친 창이 열린 작업공간의 순서가 바뀐 뒤 그 창을 닫으면 원래 작업공간의 탭 상태가 복원된다.
- 저장을 허용한 앱 정책에서(실제 파일 쓰기 전): 재정렬하면 저장이 예약되고, 이미 정렬된 경우에는 예약 상태가 그대로다.
- 앱 생성 직후(복원 경로) 첫 `workspace.list`가 정렬된 순서다.
- 새 작업공간(맨 끝에 붙음)과 이름 바꾸기 뒤 다음 호출에 제자리로 간다.
- 자동 이름 작업공간: OSC 7 폴더 보고만으로(git 갱신 없이) 새 이름 자리로 간다.
- `apply_live_config`로 켜고 끄는 것이 다음 호출에 반영된다.
- 설정 파싱: 두 키의 기본값과 `"name"`/`"manual"` 값.

검증 묶음:
1. `repo-ops/script/verify`(lint + nextest 전체).
2. 착지 전 격리 세션 시험(FORK.md "빌드 도구"의 방식): `HERDR_*` 환경을 지우고 두 키를 켠 임시 설정으로
   `target/release/herdr --session <시험이름> server`를 띄운다. 작업공간 셋(`hub`, `alpha`, `Beta`)을 만들어 순서가
   `hub, alpha, Beta`인지, `workspace.move`로 `hub`를 뒤로 옮긴 뒤 곧 제자리인지, `server stop` 뒤 다시 띄운 복원에서도 순서가
   그대로인지, `fork/handoff-server --session <시험이름> --binary target/release/herdr --yes`로 무중단 교체한 뒤에도 그대로인지 `herdr --session <시험이름> workspace list`로 확인한다.
   시험 세션은 끝나면 멈추고 그 세션 폴더를 지운다.
3. 착지 뒤 `repo-ops/script/deploy` 결과에서 설치·되읽기와 무중단 교체 결과(`handoff: ok` 또는 경고)를 기록한다.
   교체 경고가 나면 `fork/handoff-server --yes`를 한 번 다시 돌리고 그 결과를 기록한다. 그래도 실패하면 이전 서버가 그대로
   돌고 있으므로, 원인을 보고하고 `dotfiles-6lyk2`는 시작하지 않는다(그 Bead의 선행 조건은 이 Bead의 닫힘이다).
4. 운영 설정을 켜고 hub 서버에서 `hub`가 1번인지 확인하는 일은 설정을 설치하는 `dotfiles-6lyk2`가 한다.

## 5. 결정 (ADR 후보)

- 작업공간 순서 정책을 포크 서버 설정으로 소유 — 두 키를 기본값으로 되돌리면 원본 동작으로 돌아가 되돌리기 쉽다 → ADR 아님

## 6. 경계·후속

| 종류(형제\|발견) | 저장소/rig | admission 클래스 | 분할 근거 | 선행(blocked_by) | Bead ID |
|---|---|---|---|---|---|
| 형제 | dotfiles | user_request | 다른 저장소 — 교차 저장소 quick_fix(스펙 없음, Bead 본문이 산출물; 이 Bead 배포가 선행이라 `blocks`). 내용: `herdr-server-watch` 정렬부와 그 테스트 삭제, session-hub `_to_top`과 그 테스트 삭제(표시 토큰 쓰기와 찾기는 유지), `herdr-repo-tabs`·`herdr-urgent-jump`와 테스트 삭제, `fleet.toml` bin 목록에서 빼고 `[retired]`에 추가, 관련 계약 테스트 갱신, herdr `config.toml`에서 prefix+a·prefix+s 키 삭제(`settings = "prefix+shift+s"`는 그대로)·`[session] pinned_workspaces = ["hub"]`·`workspace_order = "name"` 추가, `agent_pane_state.py` 주석과 ADR dotfiles/dotfiles-awow6 소비자 목록 갱신, 이전 스펙 두 편(`2026-11-27-herdr-screen-features-design.md`, `2026-11-27-herdr-agent-state-design.md` §3.4)에 대체 안내, 설정 설치·`herdr server reload-config` 뒤 hub 서버에서 `hub`가 1번인지 확인 | herdr-bay | dotfiles-6lyk2 |

비목표: yazi 탭(`herdr-files-tab`)과 상태 지우기(`herdr-state-clear`), 서버 감시(재기동·알림), 에이전트 훅, 작업공간 토큰을 복원 때 보존하는 일.
