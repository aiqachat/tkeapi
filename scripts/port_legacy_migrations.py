#!/usr/bin/env python3
"""数据库迁移去重校验与多分支 incremental.rs 增量提取工具。

用法:
  python3 scripts/port_legacy_migrations.py --check-duplicates
  python3 scripts/port_legacy_migrations.py --from-incremental /tmp/theirs_incremental.rs
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

MIG_DIR = Path(__file__).resolve().parents[1] / "backend" / "src" / "db" / "migrations"

# 已清理的严格重复/被超集覆盖的历史冗余迁移 ID（防止合并老分支时回流）
REMOVED_REDUNDANT_IDS = frozenset({
    "playground_2026_error_mappings_v1",
    "playground_2026_gemini_nano_banana_21_scheme_v1",
    "playground_2026_viduq4_preview_scheme_v1",
    "playground_2026_viduq4_preview_scheme_v2",
    "logs_archive_table_to_bigint_v1",
    "playground_2026_volc_image_enhance_scheme_v1",
    "qwen_audio_3_1_v1",
})

CALL_RE = re.compile(
    r'(?:once_(?:heavy_)?migration!|run_once_helper)\(\s*pool\s*,\s*done\s*,\s*"([^"]+)"\s*,',
    re.MULTILINE,
)
MANUAL_RE = re.compile(r'if\s*!done\.contains\(\s*"([^"]+)"\s*\)|let\s+mig_key\s*=\s*"([^"]+)"')
# 匹配 Rust 原始字符串 / 普通字符串 / 单个圆括号，用于 O(n) 精确括号平衡
TOKEN_RE = re.compile(r'r(#*)"[\s\S]*?"\1|"(?:\\.|[^"\\])*"|[()]')


def ids_in_text(text: str) -> list[str]:
    hits = [(m.start(), m.group(1)) for m in CALL_RE.finditer(text)]
    hits += [(m.start(), m.group(1) or m.group(2)) for m in MANUAL_RE.finditer(text)]
    hits.sort(key=lambda x: x[0])
    return [i for _, i in hits if i != "unique_migration_id_vX"]


def collect_file_ids() -> tuple[list[tuple[str, str]], list[tuple[str, str]]]:
    ledger = [
        (f"ledger/{p.name}", i)
        for p in sorted((MIG_DIR / "ledger").glob("*.rs"))
        if p.name != "mod.rs"
        for i in ids_in_text(p.read_text())
    ]
    inc_path = MIG_DIR / "incremental.rs"
    inc = [("incremental.rs", i) for i in ids_in_text(inc_path.read_text())] if inc_path.exists() else []
    return ledger, inc


def find_call_end(text: str, open_paren: int) -> int | None:
    """从 `(` 起匹配配对 `)` 及尾部 `.await`/`;`，自动忽略字符串内括号。"""
    depth = 0
    for m in TOKEN_RE.finditer(text, open_paren):
        tok = m.group(0)
        if tok == "(":
            depth += 1
        elif tok == ")":
            depth -= 1
            if depth == 0:
                tail = re.match(r'\s*(?:\.await)?\s*;?', text[m.end():])
                return m.end() + (tail.end() if tail else 0)
    return None


def cmd_extract_new(src: Path, out: Path | None) -> int:
    ledger, inc = collect_file_ids()
    known = {i for _, i in ledger + inc} | REMOVED_REDUNDANT_IDS | {"unique_migration_id_vX"}
    text = src.read_text()

    new_blocks: list[tuple[str, str]] = []
    seen: set[str] = set()
    for m in CALL_RE.finditer(text):
        id_ = m.group(1)
        if id_ in known or id_ in seen:
            continue
        end = find_call_end(text, text.find("(", m.start()))
        if end is None:
            print(f"# MANUAL: unclosed migration call for {id_}", file=sys.stderr)
            continue
        seen.add(id_)
        new_blocks.append((id_, text[m.start():end].rstrip()))

    new_manual = list(dict.fromkeys(
        (m.group(1) or m.group(2))
        for m in MANUAL_RE.finditer(text)
        if (m.group(1) or m.group(2)) not in known and (m.group(1) or m.group(2)) not in seen
    ))

    if not new_blocks and not new_manual:
        print("no new migrations to port (all ids already in ledger/incremental or skipped)", file=sys.stderr)
        return 0

    lines = ["// === extracted new migrations — append to backend/src/db/migrations/incremental.rs ===", ""]
    for id_, block in new_blocks:
        lines.append(f"    // ported: {id_}")
        indented = "\n".join(("    " + ln if ln.strip() else ln) for ln in block.splitlines())
        lines.append(indented if indented.rstrip().endswith(";") else indented + ";")
        lines.append("")
    if new_manual:
        lines.append("// # MANUAL: 以下手写 Rust 迁移块需人工核对后追加到 incremental.rs：")
        lines.extend(f'//   - "{id_}"' for id_ in new_manual)

    content = "\n".join(lines) + "\n"
    if out:
        out.write_text(content)
        print(f"wrote {out} ({len(new_blocks)} blocks + {len(new_manual)} manual)", file=sys.stderr)
    else:
        sys.stdout.write(content)
    return 0


def cmd_check_duplicates() -> int:
    ledger, inc = collect_file_ids()
    seen: dict[str, str] = {}
    dups, reintroduced = [], []
    for src, i in ledger + inc:
        if i in REMOVED_REDUNDANT_IDS:
            reintroduced.append(f"{i} ({src})")
        if i in seen:
            dups.append(f"{i} ({seen[i]} vs {src})")
        else:
            seen[i] = src

    if dups:
        print("DUPLICATE ids:\n  " + "\n  ".join(dups))
    if reintroduced:
        print("REINTRODUCED redundant ids (should stay removed):\n  " + "\n  ".join(reintroduced))
    if dups or reintroduced:
        return 1
    print(f"ok: {len(ledger)} ledger + {len(inc)} incremental ids")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--from-incremental",
        "--legacy",
        dest="src",
        type=Path,
        help="对方分支的 incremental.rs（或旧 migrations.rs）路径，提取本分支未收录的新迁移",
    )
    ap.add_argument("--out", type=Path, help="写出增量片段路径（默认 stdout）")
    ap.add_argument("--check-duplicates", action="store_true", help="校验全仓迁移 ID 零重复且无已删冗余回流")
    args = ap.parse_args()

    if args.check_duplicates:
        return cmd_check_duplicates()
    if args.src:
        return cmd_extract_new(args.src, args.out)
    ap.print_help()
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
