# 포크 지침 (nakkulla/herdr)

이 저장소는 `herdrdev/herdr`의 개인 포크다. 내 기능을 얹어 쓰면서 원본 릴리스를 계속 따라간다.
원본은 외부 PR을 자동으로 닫으므로(`CONTRIBUTING.md`) 포크는 걷지 않고 계속 유지한다.
그래서 이 문서의 목표는 하나다 — **원본 릴리스를 병합할 때 충돌이 적게 나게 한다.**

`AGENTS.md`는 원본 소유 파일이고 `CLAUDE.md`는 그 파일을 가리키는 원본의 링크다. 이 문서는
`AGENTS.md` 맨 위 안내 블록의 `@FORK.md` 줄로 읽힌다. 어긋나는 곳은 이 문서가 이긴다.

## 저장소 구성

| 항목 | 값 |
|---|---|
| `origin` | `nakkulla/herdr` (내 포크, 쓰기 대상) |
| `upstream` | `herdrdev/herdr` (원본, 읽기 전용) |
| `main` | 포크 작업선. 원본 릴리스 태그 위에 내 변경을 쌓는다. 기본 브랜치 |
| `master` | 원본 `master`의 거울. 커밋하지 않는다 |
| 이슈 추적 | Beads, 접두어 `herdr` (중앙 서버). `.beads/`는 `.git/info/exclude`로 제외 |
| GitHub Actions | 포크에서는 꺼 둔다. 원본의 릴리스·웹사이트·CI workflow가 포크 push마다 돌지 않게 한다 |

원본으로 나가는 행위는 하지 않는다: `herdrdev/herdr`에 PR·이슈를 열거나 push하지 않는다.
`gh` 명령에는 `--repo nakkulla/herdr`를 붙인다(포크 clone은 `gh`가 원본을 기본 대상으로 잡을 수 있다).

## 원본 규칙 중 포크에서 달리 적용하는 것

| 원본 `AGENTS.md` | 포크에서 |
|---|---|
| 커밋 전 `just check` | `repo-ops/script/verify`를 돌린다. `just check`는 Windows SDK가 있어야 한다 |
| 커밋 메시지를 먼저 제안하고 합의 | 하지 않는다. 형식만 지킨다 |
| External contributor guardrail | 포크 안 작업에는 적용하지 않는다. 원본으로 나가는 행위 금지만 남는다 |
| Maintainer / Local Can machine workflow | 해당 없음 |

그대로 따르는 것: 설계 원칙(상태와 런타임 분리, 순수 render, 플랫폼 코드 격리), 테스트 위치,
소문자 conventional commit 제목(`feat: …`, `fix: …`, 설명은 한국어 가능), AI 공동 작성자 줄 없음,
`README.md`·`CHANGELOG.md`·`docs/`·`distribution/`를 고치지 않는 것.

## 충돌을 줄이는 규칙

충돌은 원본과 내가 같은 줄을 고칠 때만 난다. 원본 파일에 닿는 면적을 작게 유지한다.

1. **새 파일에 쓴다.** 기능의 몸통은 새 모듈·새 파일에 두고, 원본 파일에는 그것을 부르는
   몇 줄만 넣는다. 포크 전용 파일은 `fork/`, `repo-ops/`, 루트의 `FORK.md`에 둔다.
2. **원본 코드를 다듬지 않는다.** 포맷 변경, 이름 바꾸기, 파일 이동, 리팩터, 주석 정리,
   import 재정렬을 하지 않는다. 기능과 무관한 한 줄도 병합 때 충돌이 된다.
3. **끼워 넣는 자리를 고른다.** 원본 파일에 줄을 더할 때는 기존 줄을 고치기보다 새 줄을 더하고,
   목록·match·테이블에서는 맨 끝이 아닌 관련 항목 옆에 넣는다(맨 끝은 원본도 자주 더하는 자리다).
4. **기본값은 원본 동작이다.** 포크 기능은 설정 키로 켜고, 키가 없으면 원본과 똑같이 동작한다.
   원본 테스트가 고치지 않고도 통과해야 한다.
5. **원본 테스트를 고치지 않는다.** 포크 기능의 테스트는 새 테스트로 더한다. 원본 테스트가
   깨지면 4번을 어긴 것이다.
6. **원본 소유 문서·설정을 건드리지 않는다.** `AGENTS.md`(맨 위 안내 블록 제외), `CLAUDE.md`, `.gitignore`,
   `.github/`, `justfile`, `Cargo.toml`의 버전, `docs/`, `README.md`, `CHANGELOG.md`.
   의존성을 더해야 하면 `Cargo.toml`·`Cargo.lock` 충돌을 감수한다는 뜻이므로 먼저 대안을 찾는다.
   예외: `docs/superpowers/`는 포크 전용(워크플로 스펙·계획 자리)이고, 이를 git이 추적하도록
   `.gitignore`의 docs 예외 묶음에 두 줄을 더했다. 나머지 `docs/`는 여전히 원본 소유다.
7. **포크 변경을 아래 표에 적는다.** 기능 하나에 한 줄. 병합 때 무엇을 지켜야 하는지 이 표가 말한다.

커밋 전에 벌어진 정도를 본다:

```bash
git diff --stat "$(git describe --tags --abbrev=0 --match 'v*')"...HEAD
```

### 포크 변경 목록

| 기능 | 설정 키 | 닿는 원본 파일 | Bead |
|---|---|---|---|
| (포크 지침·검증·배포 — 포크 전용 파일) | | `AGENTS.md` 맨 위 안내 블록 | herdr-49i |
| 서버 교체 뒤 화면 자동 재접속 (`src/client/fork_reattach.rs`) | 없음 — 원본은 이때 종료만 하므로 끌 이유가 없다. 교체 신호 문구가 바뀌면 그 모듈의 테스트가 깨진다 | `src/client/mod.rs` 3줄 | herdr-58w |
| 마지막 탭·창이 닫혀도 작업공간을 셸 탭 하나로 남김 (`src/app/api/fork_keep_workspace.rs`) | `[session] keep_workspace_on_last_close`, 기본 false. 필드는 `pub(crate)`라 원본 설정 문서 검사(`scripts/config_reference_check.py`)가 건너뛴다 — 원본 `docs/`에 적지 않는다 | `src/app/api.rs` 2줄, `src/app/api/tabs.rs`·`panes.rs` 각 1줄, `src/app/mod.rs` 5줄, `src/config/model.rs` 7줄 | herdr-978 |
| 워크플로 스펙 자리 `docs/superpowers/` 추적 | 없음 | `.gitignore` 2줄 | herdr-fcv |
| 사이드바 작업공간 줄 더블클릭으로 작업공간 메뉴 열기 (`src/client/shell/fork_workspace_menu.rs`) | 없음 — 원본에서 같은 줄 더블클릭은 같은 작업공간을 두 번 고를 뿐이다. 우클릭을 앱에 넘기지 않는 터미널(iTerm2 3.7.9 실측)용 | `src/client/shell.rs` 1줄, `src/client/shell/state.rs` 2줄, `src/client/shell/mouse.rs` 1줄 | herdr-375 |
| 작업공간 고정·이름순 정렬 (`src/app/fork_workspace_order.rs`) | `[session] pinned_workspaces`(기본 빈 목록), `workspace_order`(`"manual"` 기본 \| `"name"`). 둘 다 기본이면 원본과 똑같다. 필드는 `pub(crate)`라 원본 설정 문서 검사(`scripts/config_reference_check.py`)가 건너뛴다 — 원본 `docs/`에 적지 않는다 | `src/app/mod.rs` 9줄, `src/config/model.rs` 21줄, `src/server/headless.rs` 9줄 | herdr-bay |
| 사이드바 접기·펴기 버튼을 맨 아래 여러 줄로 확대 (`src/client/shell/fork_sidebar_toggle.rs`) | `[ui] sidebar_toggle_rows`, 기본 0. 필드는 `pub(crate)`라 원본 설정 문서 검사가 건너뛴다. 원본 `docs/`에 적지 않는다 | `src/config/model.rs` 2줄, `src/client/shell.rs`·`state.rs`·`tests/mod.rs` 각 1줄, `config.rs` 2줄, `sidebar.rs` 9줄, `endpoint_sidebar.rs` 4줄 | herdr-el6 |
| 사이드바 에이전트 창을 설정한 표지에 따라 폴더로 묶기 (`src/client/shell/fork_agent_folders.rs`) | `[ui] agent_folders`, 기본 빈 목록. 폴더의 `always_show`(기본 false)를 켜면 빈 폴더도 표시한다. 펼친 사이드바에서 폴더 머리와 소속 창이 한 목록으로 스크롤되며, 소속 창의 작업공간 표시는 폴더 이름으로 바뀐다. 폴더 열림 상태는 클라이언트 화면 설정에 저장한다. 설정 필드는 `pub(crate)`라 원본 설정 문서 검사가 건너뛴다 | `src/config/model.rs` 12줄, `src/client/shell.rs`·`tests/mod.rs` 각 1줄, `composition.rs`·`preferences.rs`·`render.rs` 각 2줄, `config.rs` 5줄, `state.rs` 4줄, `mouse.rs` 7줄, `sidebar.rs` 19줄 | herdr-7kp, herdr-e4m, herdr-7i3 |
| 작업공간 메뉴에서 사이드바 폭을 4칸씩 줄이거나 늘림 | `[ui] sidebar_toggle_rows`가 양수이고 사이드바가 펼쳐져 있을 때 표시. 경계 드래그와 같은 폭 제한과 저장 방식을 사용한다 | `src/client/shell/context_menu.rs`·`state.rs`·`mouse.rs`, 포크 모듈 `fork_workspace_menu.rs` | herdr-bf9 |
| 재시작·무중단 교체 뒤 같은 창에 무기한 표지 복원 | `[session] persist_pane_metadata_tokens`, 기본 false. 켜면 다른 도구의 무기한 표지도 키와 값이 세션 파일에 기록된다 | 원본 줄 수(+추가/−삭제) · `src/config/model.rs` +2, `src/metadata_tokens.rs` +8, `src/app/mod.rs` +19/−4, `session.rs` +5/−9, `api/panes.rs` +5, `src/persist.rs` +8/−1, `persist/io.rs` +19/−4, `restore.rs` +26/−9, `writer.rs` +11/−1, `src/server/handoff.rs` +3/−3, `headless/lifecycle.rs` +1/−7, `client_shell.rs` +1/−1 | herdr-46e |
| 승인한 창 상태로 조회·포커스·입력·종료하고 셸 연결에 기한부 고정권을 부여 | `[session] conditional_window_actions` (기본 false, 서버 시작 시 적용), `fork.window.capabilities`로 지원 연산 확인 | 원본 줄 수 · `src/api/mod.rs` +1, `server.rs` +26/−5, `src/app/api.rs` +1, `mod.rs` +5, `src/config/model.rs` +2, `src/pane.rs` +9, `src/platform/mod.rs` +4, `src/pty/actor/unix.rs` +15, `src/server/headless.rs` +11, `headless/bootstrap.rs` +2, `lifecycle.rs` +1, `src/terminal/mod.rs` +2, `runtime.rs` +10 | herdr-272 |
| 조건부 입력의 입력 바인딩(`bind: "input"`) — 화면 세대 대신 입력 세대·전경으로 대상을 묶고 쓰기 뒤 입력 세대를 돌려줌 | 기존 `[session] conditional_window_actions`, `fork.window.capabilities`의 `features`에 `input_binding` | 없음 — 포크 모듈만(`src/app/api/fork_conditional.rs`, `src/pty/actor/fork_conditional.rs`, `src/terminal/fork_conditional.rs`) | herdr-i1x |
| 무중단 서버 교체에서 명령 창의 종료 정책 보존 | 없음. 정책 항목이 없는 예전 인계에는 기존 명령 인수 기준을 적용한다 | `src/handoff_runtime.rs`, `src/pane.rs`, `src/persist/restore.rs`, `src/server/headless/lifecycle.rs` | herdr-wms |

## 원본 릴리스 따라가기

원본의 **릴리스 태그**(`v0.9.6` 같은)만 `main`에 병합한다. `upstream/master` 끝은 미출시
상태이므로 병합하지 않는다. rebase는 쓰지 않는다 — 강제 push가 필요하고 같은 충돌을 반복해서 푼다.

```bash
git fetch upstream --tags
git worktree add -b sync/v0.9.6 .worktrees/sync-v0.9.6 origin/main
cd .worktrees/sync-v0.9.6
git merge v0.9.6            # 충돌은 위 표를 보며 푼다
repo-ops/script/verify      # 통과해야 한다
git push origin HEAD:main   # 부모가 둘인 병합 커밋 그대로, 빨리감기로 올린다
```

- 병합 커밋은 **부모 둘을 그대로** 올려야 한다. squash하면 원본 쪽 부모가 사라져 다음 병합에서
  같은 충돌이 전부 다시 난다. dotfiles 워크플로의 착지 도구(`land-quick-fix.py`, PR squash 병합)는
  부모가 하나인 커밋만 만들므로 이 병합에는 쓰지 않는다. 마지막 `git push`는 사람이 실행한다.
- 병합할 때마다 확인한다: `rust-toolchain.toml`의 Rust 버전, `crates/ghostty-vt/build.rs`가
  요구하는 Zig 버전, `justfile`의 `lint`·`ci-tests` 레시피 이름, `.github/workflows/ci.yml`의
  macOS 테스트 필터. 바뀌었으면 도구를 맞추고 `repo-ops/script/verify`·`deploy`를 고친다.
- `git config rerere.enabled true`를 켜 두면 한 번 푼 충돌을 다시 쓴다.
- push 뒤 배포는 자동으로 돌지 않는다. 아래 "배포"의 수동 명령으로 돌린다.

## 빌드 도구 (macOS)

```bash
brew install rustup just cargo-nextest zig@0.16
rustup toolchain install 1.96.1 --component clippy,rustfmt
```

`rustup`과 `zig@0.16`은 Homebrew가 PATH에 걸지 않는다. 손으로 빌드할 때는:

```bash
export PATH="/opt/homebrew/opt/rustup/bin:$PATH" ZIG=/opt/homebrew/opt/zig@0.16/bin/zig
```

herdr 창 안에서 새 빌드를 시험할 때는 `HERDR_*` 환경을 지우고 이름 있는 격리 세션을 쓴다.
라이브 서버에 시험하지 않는다.

```bash
env -u HERDR_SOCKET_PATH -u HERDR_CLIENT_SOCKET_PATH -u HERDR_ENV \
  target/release/herdr --session <시험이름> server
```

## 검증

`repo-ops/script/verify` — 후보 checkout에서 원본의 PR 검사를 돌린다. 전부 차단 단계다.

| 단계 | 내용 |
|---|---|
| `just lint` | `cargo fmt --check`, `cargo clippy -D warnings` |
| `just ci-tests 'not binary(live_handoff)'` | nextest 전체(원본 macOS CI와 같은 필터), 스크립트 테스트 |

뺀 것: `just windows-lint`(Windows SDK 필요). 기준선(v0.9.5, 2026-12-01): 테스트 3,824개 통과, 약 95초.

## 배포

`repo-ops/script/deploy` — `main`에 착지한 SHA를 릴리스 빌드해 `~/.local/bin/herdr`에 설치하고
바이트를 되읽는다. `~/.local/bin`이 PATH에서 Homebrew보다 앞이라 `brew upgrade`가 덮어쓰지 못한다.
포크 빌드와 원본 릴리스는 같은 버전 문자열을 내므로 설치 증거는 버전이 아니라 바이트 비교다.

설치·되읽기 뒤 기본 세션 서버가 돌고 있으면 아래 **무중단 교체**(`fork/handoff-server --yes`)까지
한다. 이 단계는 경고 단계다: 실패하면 이전 서버가 그대로 돌고, 배포는 성공으로 끝나며
`repo-ops deploy: warn: handoff: <원인>` 줄과 Discord `ops` 알림만 남는다. 그때는 손으로 다시 교체한다.
서버를 재시작하지는 않는다. 이름 있는 세션 서버는 교체하지 않는다.

워크플로 착지는 배포를 자동으로 돌린다. 손으로 push한 뒤(원본 병합 등)에는:

```bash
python3 ~/.claude/skills/workflow/scripts/run-repo-ops-deploy.py \
  --repo ~/GitHub/herdr --remote origin --base main \
  --target-sha <올린 커밋 40자> --pinned-base <그 직전 origin/main 40자>
```

## 서버 교체

배포가 기본 세션 서버를 자동으로 교체한다. 손으로 할 때는 배포의 교체가 실패했을 때,
또는 이름 있는 세션(`--session <이름>`)을 바꿀 때다.

**무중단 교체** — 창 안 프로세스를 유지한 채 서버만 바꾼다:

```bash
fork/handoff-server          # 무엇을 할지만 보여 준다
fork/handoff-server --yes    # 실행
```

실행 중인 서버에 `server.live_handoff` API로 새 바이너리 경로를 넘긴다. 이전 서버가 창의 터미널을
새 서버로 넘기고 끝난다. 알아 둘 것:

- 원본이 "실험적"으로 표시한 기능이다. 붙어 있던 화면(클라이언트)은 끊긴다. 포크 빌드 화면은
  새 서버가 소켓을 잡을 때까지(최대 30초) 기다렸다가 같은 명령으로 스스로 다시 실행해 붙는다
  (`src/client/fork_reattach.rs`). 그보다 오래된 화면은 종료되므로 `herdr`를 한 번 다시 실행한다.
  교체 순간의 API 요청·대기·구독은 끊길 수 있다.
- 실측(2026-12-01): 격리 세션에서 Homebrew 0.9.5 서버 → 포크 빌드 서버, 창 프로세스 PID 유지,
  교체 뒤 창 목록·읽기 정상. 라이브 서버(창 4개)도 교체 뒤 창이 모두 살아 있었다. 포크 빌드 화면은
  교체 0.3초 뒤 같은 PID로 다시 붙었다.
- 실패하면 이전 서버가 그대로 남는다(커밋 전 되돌림). 스크립트가 거절 사유를 그대로 보여 준다.
- Worker(beads-ui가 띄우는 `claude -p`)는 herdr 밖에서 돌아 교체와 무관하다. 창 안 세션은 프로세스가
  유지되고, 교체 순간의 herdr API 호출(상태 보고 등)만 실패할 수 있다.

**재시작** — 무중단 교체가 안 될 때. 창 배치는 복원되지만 창 안 프로세스는 모두 끝난다:

```bash
herdr server stop && herdr
```

## 작업 흐름

- 추적은 Beads(`bd`, 접두어 `herdr`). 포크에 넣을 기능 목록의 출발점은 `dotfiles-ywld6`이다.
- 변경은 `.worktrees/` 아래 작업 폴더에서 하고 dotfiles 워크플로로 `main`에 착지한다.
  예외는 위의 원본 릴리스 병합 하나다.
- 기능을 더하면 "포크 변경 목록"에 한 줄을 더한다.
