#!/bin/bash
set -eu

# Python is already required by deploy. Capture argv without splitting multiline notices.
exec python3 -I - "$(dirname "$0")/deploy" <<'PY'
import json
from pathlib import Path
import subprocess
import sys
import tempfile

source = Path(sys.argv[1]).read_text()
causes = [
    "handoff refused, the old server keeps running: {}",
    "handoff answered ok but no server from test is running",
    "no running server for this session (status: not running)",
    "unreadable handoff response: b'bad'",
    "TimeoutError: timed out",
    "unexpected error",
]


def replace_once(script, old, new):
    if script.count(old) != 1:
        raise SystemExit(f"expected one occurrence of {old!r}")
    return script.replace(old, new)


def executable(file, content):
    file.write_text(content)
    file.chmod(0o755)


def sender_contract(args):
    return (
        args[:6] == ["--channel", "ops", "--severity", "failure",
                     "--title", "herdr 배포: 서버 교체 실패"]
        and len(args) == 7 and args[6].startswith("무슨 일 · ")
    )


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    repo = root / "repo"
    home = root / "home"
    tools = home / "bin"
    deploy = repo / "repo-ops/script/deploy"
    tools.mkdir(parents=True)
    deploy.parent.mkdir(parents=True)
    (repo / "fork").mkdir()
    env = dict(HOME=str(home), TMPDIR=str(root), PATH=f"{tools}:/usr/bin:/bin",
               GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null",
               ZIG=str(tools / "zig"), REPO_OPS_REPO_ROOT=str(repo),
               REPO_OPS_TARGET_BASE="main")

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=repo, env=env, text=True).strip()

    git("init", "-q")
    (repo / "Cargo.toml").write_text('version = "1.2.3"\n')
    executable(tools / "zig", "#!/bin/sh\nexit 0\n")
    executable(tools / "cargo", """#!/bin/sh
set -eu
mkdir -p target/release
cp "$HOME/bin/herdr" target/release/herdr
""")
    executable(tools / "herdr", """#!/bin/sh
case "$*" in
    --version) echo 'herdr 1.2.3' ;;
    'status server') echo "status: $SERVER" ;;
    *) exit 2 ;;
esac
""")
    (repo / "fork/handoff-server").write_text("""
import os
from pathlib import Path
Path(os.environ["HOME"], "handoff").touch()
if os.environ["CAUSE"]:
    raise SystemExit(os.environ["CAUSE"])
""")
    executable(tools / "discord", """#!/usr/bin/env python3
import json, os, sys
with open(os.path.join(os.environ["HOME"], "calls"), "a") as log:
    print(json.dumps(sys.argv[1:]), file=log)
sys.exit(int(os.environ["DISCORD_EXIT"]))
""")

    def prepare(script):
        executable(deploy, replace_once(script, "brew_prefix=/opt/homebrew", 'brew_prefix="$HOME"'))
        git("add", "Cargo.toml", "fork/handoff-server", "repo-ops/script/deploy")
        git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
            "commit", "-qm", "fixture")
        env["REPO_OPS_TARGET_SHA"] = git("rev-parse", "HEAD")

    def run(cause="", server="running", discord_exit=0):
        log = home / "calls"
        log.write_text("")
        marker = home / "handoff"
        if marker.exists():
            marker.unlink()
        result = subprocess.run([str(deploy)], cwd=repo, text=True, capture_output=True,
                                env=dict(env, CAUSE=cause, SERVER=server, DISCORD_EXIT=str(discord_exit)))
        handoff = "failed" if cause else "ok"
        if server != "running":
            handoff = "skipped (no running default server)"
        warnings = [f"repo-ops deploy: warn: handoff: {cause}"] if cause else []
        if discord_exit:
            warnings.append("repo-ops deploy: warn: discord notification failed")
        calls = [json.loads(line) for line in log.read_text().splitlines()]
        observed = [line for line in result.stderr.splitlines()
                    if line.startswith("repo-ops deploy: warn:")]
        if (result.returncode or marker.exists() != (server == "running")
                or not result.stdout.startswith("repo-ops deploy ok: ")
                or not result.stdout.endswith(f" handoff={handoff}\n")
                or observed != warnings or len(calls) != int(bool(cause))):
            raise SystemExit(f"{cause or handoff}: {result!r}, calls={calls!r}")
        if cause:
            return calls[0]

    prepare(source)
    for cause in causes:
        args = run(cause)
        if not sender_contract(args):
            raise SystemExit(f"sender_contract failed: {args[:-1]!r}")
    run()
    run(server="not running")
    if not sender_contract(run(causes[0], discord_exit=1)):
        raise SystemExit("sender_contract failed on Discord error")

    severity = " --severity failure"
    direct = '"$HOME/bin/discord"'
    wrapper = """send_notice() {
            shift 4
            "$HOME/bin/discord" --channel ops "$@"
        }
        send_notice"""
    for name, script in [
        ("missing", replace_once(source, severity, "")),
        ("wrapper", replace_once(source, direct, wrapper)),
        ("wrong", replace_once(source, severity, " --severity warning")),
        ("duplicate", replace_once(source, severity, severity * 2)),
    ]:
        prepare(script)
        if sender_contract(run(causes[0])):
            raise SystemExit(f"sender_contract accepted {name}")

print("sender_contract: 6 causes, success, stopped, Discord error, 4 negative cases passed")
PY
