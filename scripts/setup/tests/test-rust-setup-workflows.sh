#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
python3 - "$root" <<'PY'
import pathlib
import re
import sys

workflows = pathlib.Path(sys.argv[1]) / '.github/workflows'
expected = {
    'archive-topic-branch.yml': 1, 'automation-quality.yml': 4,
    'build-release-binaries.yml': 1, 'check-code.yml': 1, 'check-fmt.yml': 1,
    'check-lint.yml': 1, 'ci.yml': 1, 'dependency-security.yml': 1,
    'prepare-release.yml': 1, 'publish-status.yml': 1, 'release-readiness.yml': 1,
    'release.yml': 5, 'rerun-queued-ci.yml': 1, 'test.yml': 1, 'update-homebrew-tap.yml': 1,
}
command = 'bash scripts/setup/setup-rust-toolchain.sh'
target_suffixes = {
    'build-release-binaries.yml': ' --target "$TARGET"',
    'test.yml': ' ${TARGET:+--target "$TARGET"}',
}
for name, count in expected.items():
    text = (workflows / name).read_text()
    steps = re.split(r'(?m)^      - ', text)[1:]
    setups = [step for step in steps if step.startswith('name: Set up ') and 'Rust toolchain' in step.splitlines()[0]]
    assert len(setups) == count, (name, 'missing setup blocks')
    for step in setups:
        assert '        shell: bash' in step, (name, 'setup must use Bash')
        run = next(line.strip() for line in step.splitlines() if 'bash scripts/setup/setup-rust-toolchain.sh' in line)
        assert run == command + target_suffixes.get(name, ''), (name, run)
    if name in target_suffixes:
        assert 'TARGET: ${{ matrix.target }}' in setups[0]
for path in workflows.glob('*.yml'):
    assert not re.search(r'\b(?:ubuntu|macos|windows)-latest\b', path.read_text()), path
    assert not re.search(r'rustup\s+(toolchain\s+install|target\s+add|show)', path.read_text()), path
print('Rust setup workflow contracts passed.')
PY
