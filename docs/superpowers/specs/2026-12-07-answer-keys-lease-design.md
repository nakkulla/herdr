---
scope:
  - src/app/api/fork_conditional.rs
  - src/app/api/fork_conditional/
---

# 첫 프로세스가 전경인 창에서 고정권을 건 보기 응답

## 목표

Hermes 허브가 에이전트를 셸 없이 첫 프로세스로 띄운 창에서도 조건부 보기 응답(`answer_keys`)을 상태표 확인을 거쳐 한 번만 적용할 수 있게 한다. Herdr는 첫 프로세스가 전경인 창을 셸로 보고 고정권 없는 입력을 거부하는데, 보기 응답만 고정권을 붙일 수 없어서 이런 창에는 어느 쪽으로도 답할 수 없다. 보기 응답도 글 입력·제출과 같은 규칙으로 고정권을 받게 해 이 막힘을 푼다. 고정권 없이 첫 프로세스 창에 쓰지 않는 기존 보호는 그대로 둔다.

2026-12-07 일회용 서버 재현(설치본, 소스 HEAD `7a7f7d6dd6a3ea3e778045194a92ed8096c3a358`): 같은 창에서 `answer_keys` 임대 없음 → `lease_expired`, `answer_keys`+`lease_id` → `invalid`, 임대를 붙인 `send_text` → `applied`.

비목표:
- 창 생성 방식(기본 셸 / 명령 직접 실행)을 기록해 셸을 판정하는 방식 — 이 대화에서 고르지 않았다(아래 결정).
- dotfiles 허브 어댑터의 사용과 실제 Telegram 경로 확인 — dotfiles-2tsiy
- 하위 창까지 출력·입력 세대를 대조하는 조건부 닫기 — herdr-sb4

## 검증된 전제

- 실행 요청 검사가 `lease_id`를 글 입력·제출에만 허용해 `answer_keys`+`lease_id`가 `invalid`가 된다 — src/app/api/fork_conditional.rs:82, src/app/api/fork_conditional.rs:85
- 입력 갈래는 첫 프로세스 pid와 전경 프로세스 그룹이 같으면 셸로 보고, 임대 없는 요청을 `lease_expired`로 거부한다. 임대 id 불일치·만료는 `lease_expired`, 임대가 있는데 id가 없으면 `lease_conflict`다 — src/app/api/fork_conditional.rs:438, src/app/api/fork_conditional.rs:441, src/app/api/fork_conditional.rs:442, src/app/api/fork_conditional.rs:443
- 고정권은 첫 프로세스가 전경일 때만 발급되고 연결에 그 전경 pid·시작 세대를 묶는다. 연결 생존 검사가 전경 그룹과 시작 세대를 다시 확인한다 — src/app/api/fork_conditional.rs:418, src/app/api/fork_conditional.rs:421, src/api/fork_conditional.rs:47, src/api/fork_conditional.rs:51, src/api/fork_conditional.rs:52
- 임대를 건 쓰기도 같은 `fork_write`로 전달된다. 상태표는 쓰기가 성공하거나 결과가 불명(`unknown`)일 때만 소비되고, 큐가 가득 차는 등 쓰기 전에 거절되면 남는다. 적용 뒤에는 임대의 입력 세대를 새 세대로 갱신한다 — src/app/api/fork_conditional.rs:448, src/app/api/fork_conditional.rs:449, src/app/api/fork_conditional.rs:450, src/app/api/fork_conditional.rs:454, src/pty/actor/fork_conditional.rs:84
- 허브는 `layout.apply`의 `command` 목록으로 창을 띄우고, Herdr는 이를 셸 없이 argv로 실행한다. 그래서 에이전트가 곧 첫 프로세스다 — dotfiles `src/shell/lib/session_hub/herdr.py:436`(main), src/workspace/tab.rs:139, src/workspace/tab.rs:364
- `answer_keys`가 받는 키는 설정 키 조합 파서가 인식하고 대상 터미널에서 빈 바이트열이 아닌 값으로 인코딩되는 키다(`ctrl+c`, `escape` 포함). 키보드 프로토콜을 협상하지 않은 창의 `super+a`처럼 빈 바이트열이 되면 `invalid`다 — src/app/api_helpers.rs:11, src/app/api_helpers.rs:34, src/pane/terminal.rs:2048, src/app/api/fork_conditional.rs:486
- 기능 조회는 `run_id`와 `operations` 목록을 돌려준다. 소비자 초안은 두 필드만 읽고 나머지는 무시한다 — src/app/api/fork_conditional.rs:270, dotfiles 보존 워크트리(HEAD 29ee19143c8b39364595cb67d29f092aaf7215a9 위 미커밋 수정본, 파일 SHA-256 929e499af8ef6680dd3edddd3e577ed8025efe51fa576e20e85a53cdedc88fab) `src/shell/lib/session_hub/herdr.py:251`
- 소비자 초안은 첫 프로세스가 전경인 창에서 고정권을 받아 보기 응답에 `lease_id`를 붙인다 — 같은 미커밋 수정본 `src/shell/lib/session_hub/herdr.py:310`, `src/shell/lib/session_hub/herdr.py:403`. 커밋 29ee19143c8b39364595cb67d29f092aaf7215a9 자체에는 이 처리가 없다
- 기존 시험의 `lease_expired` 기대 세 곳은 모두 셸 창에 `lease_id`를 붙인 요청(임대 불일치 갈래)이다. 임대 없는 셸 입력 거부를 직접 검사하는 시험은 없다 — src/app/api/fork_conditional/tests.rs:158, src/app/api/fork_conditional/tests.rs:294, src/app/api/fork_conditional/tests.rs:301
- 이전 설계는 고정권을 "일반 셸 입력"에 둔다고 적었다 — docs/superpowers/specs/2026-12-05-conditional-window-actions-design.md:31, docs/superpowers/specs/2026-12-05-conditional-window-actions-design.md:32

## 설계

1. `answer_keys` 실행 요청은 선택 인자 `lease_id`를 받는다. `send_text`·`submit`과 같은 임대 갈래를 그대로 탄다: 맞는 임대면 그 연결로 한 번 쓰고, id 불일치·만료는 `lease_expired`, 임대가 걸린 대상에 id 없이 보내면 `lease_conflict`, 첫 프로세스가 전경인 창에 임대 없이 보내면 지금처럼 `lease_expired`다. 첫 프로세스가 전경이 아닌 창(셸 아래 에이전트)에서 임대 없는 보기 응답은 지금과 같이 적용된다.
2. 상태표 소비 규칙은 바뀌지 않는다. 표 하나로 쓰기는 한 번이고, 표는 쓰기가 성공(`applied`)하거나 결과가 불명(`unknown`)일 때 소비된다. 쓰기 전에 거절된 경우(예: 큐 가득 참 `state_changed`)에는 표가 남는 기존 동작을 그대로 둔다. `applied` 뒤 같은 표를 다시 내면 `state_changed`다. 임대를 건 보기 응답이 적용되면 그 임대의 입력 세대도 글 입력과 같이 갱신되어, 새로 읽은 표로 같은 `lease_id`를 계속 쓸 수 있다.
3. 기능 조회 응답에 선택 필드 `features`를 더하고, 고정권 연산을 지원하는 서버에서는 `"answer_keys_lease"`를 싣는다. `operations`는 호출 가능한 연산 이름만 담으므로 그대로 둔다. 이 표지가 없는 서버에 `lease_id`를 붙인 보기 응답은 효과 없이 `invalid`로 거절되므로 소비자는 표지가 없으면 그 버튼만 끈다.
4. 이 문서는 2026-12-05 설계 4·5항의 고정권 범위 문장을 대체한다: Herdr는 셸과 첫 프로세스로 띄운 에이전트를 구별하지 않으므로, 고정권은 "첫 프로세스가 전경인 창에 대한 모든 입력(글 입력·제출·보기 응답)"에 쓴다. 셸 명령 정책과 보기·질문의 의미 판단은 계속 허브(dotfiles)가 맡는다. 고정권 보유자가 셸 창에 특수키(설정 키 파서가 인식하고 빈 바이트열이 아닌 키)를 보낼 수 있게 되지만, 이미 글 입력과 제출로 명령을 실행할 수 있으므로 권한이 넓어지지 않는다.

결정: 셸 판정(첫 프로세스 pid = 전경 그룹)과 고정권 발급 조건은 바꾸지 않는다 — 고정권 없이 첫 프로세스 창에 쓰지 않는 보호가 이 판정에 기대고, 원본 파일을 건드리지 않고 고칠 수 있다.
결정: 창 생성 방식을 기록하는 방식(대안: 생성 기록, 생성 기록+고정권)은 쓰지 않는다 — 원본 `pane.rs`·`runtime.rs`·무중단 교체 인계 구조를 고쳐 병합 충돌 면적이 늘고, 셸에서 `exec`로 바꾼 창은 여전히 막히며, 소비자 초안도 바꿔야 한다(2026-12-07 사용자 선택).

변경은 포크 전용 파일 `src/app/api/fork_conditional.rs`와 그 시험 파일 안에서 끝난다. 원본 파일에 닿지 않으므로 FORK.md 포크 변경 목록은 herdr-272 줄 그대로다.

## 수용 기준과 검증

시험은 `src/app/api/fork_conditional/tests.rs`에 더한다. 기존 시험은 고치지 않는다. 시험 이름은 예시다.

| 기준 | 검증 | 구현 전 |
|---|---|---|
| 셸 없이 argv로 띄운 창(예: `split_pane_argv`로 띄운 `cat`)에서 고정권을 받은 뒤 `answer_keys`+`lease_id`가 `applied`이고 바이트가 한 번만 들어간다. `applied` 직후 같은 표 재사용은 `state_changed`, 입력 세대는 +1. 이어서 새 표를 읽어 같은 `lease_id`로 보낸 두 번째 입력도 `applied`다(임대 세대 갱신 확인) | 예: `answer_keys_with_lease_reach_a_directly_launched_first_process_once` | `lease_id` 때문에 `invalid`로 실패 |
| 같은 창에서 고정권을 받기 전에 보낸 임대 없는 `answer_keys`는 `lease_expired`이고 쓰지 않는다 | 위 시험 안의 보존 검사(고정권 획득 전에 검사) | 이미 통과(보존 검사) |
| `answer_keys`에 틀린·만료된 `lease_id`는 `lease_expired`, 임대가 걸린 대상에 id 없이 보내면 `lease_conflict`, 어느 경우도 쓰지 않는다 | 예: `answer_keys_lease_mismatch_and_conflict_write_nothing` | 틀린 id 경우가 `invalid`로 실패 |
| 기본 셸 창에서 임대 없는 `send_text`·`answer_keys`는 `lease_expired`이고 쓰지 않는다 | 예: `shell_input_without_lease_is_still_rejected` | 이미 통과(보존 검사) |
| 기능 조회가 고정권 지원 서버에서 `features`에 `answer_keys_lease`를 싣고 `operations`는 바뀌지 않는다 | 예: `capabilities_advertise_answer_keys_lease` | 필드가 없어 실패 |
| 기존 조건부 창 시험과 저장소 전체 검사 통과 | `repo-ops/script/verify` | 보존 검사 |

## 착지 뒤 확인

1. 배포 스크립트 `repo-ops/script/deploy`가 착지 SHA를 설치하고 바이트를 되읽은 뒤 기본 서버를 무중단 교체한다. 교체 실패는 경고로 남으므로 `fork/handoff-server --yes`로 손으로 교체하고 출력의 `handoff ok`를 확인한다(`--yes` 없이는 예정 작업만 보여 주고 끝난다).
2. dotfiles-2tsiy 구현이 실행 중인 서버의 기능 조회에서 `features`의 `answer_keys_lease`를 확인하고, 일회용 서버의 argv 창에서 `answer_keys`+`lease_id` → `applied`를 재현한다.
3. 중단되면 1의 설치 바이트 비교부터 다시 한다.

## 결정 (ADR 후보)

- 없음 — 이 포크에는 ADR 묶음이 없고, 바뀌는 것은 포크 전용 조건부 창 프로토콜의 고정권 범위 하나라 이 스펙의 결정 줄로 충분하다.
