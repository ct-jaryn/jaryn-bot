#!/usr/bin/env python3
"""
Bot 2.0 自动化防臃肿与架构适应度门禁（Architecture Fitness Gate）。
强制校验：
1) 生产 Rust 单文件 <= 300 行（仅 win32/ffi.rs 豁免 <= 350 行）
2) 生产 Rust 单函数 <= 60 行、单函数参数 <= 6 个（不含 self）
3) 前端单模块 <= 250 行，且 index.html 禁止内联 <script> 逻辑块
4) 5 层 9 Crate 严格单向 DAG 依赖矩阵
5) 除 bot-store 外生产源码零原始 SQL 泄漏
6) 注册的 bzemp_* 工具清单与 docs/mcp-tools-and-api.md 完全一致
"""
import glob
import os
import re
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAX_RS_LINES = 300
MAX_FFI_LINES = 350
MAX_FN_LINES = 60
MAX_FN_PARAMS = 6
MAX_ASSET_LINES = 250

ALLOWED_INTERNAL_DEPS = {
    "bot-core": set(),
    "bot-store": {"bot-core"},
    "bot-policy": {"bot-core"},
    "bot-vault": {"bot-core"},
    "bot-desktop": {"bot-core"},
    "bot-browser": {"bot-core"},
    "bot-baizhi": {"bot-core"},
    "bot-brain": {"bot-core"},
    "bot-runtime": {
        "bot-core",
        "bot-store",
        "bot-policy",
        "bot-vault",
        "bot-desktop",
        "bot-browser",
        "bot-baizhi",
        "bot-brain",
    },
    "bot-app": {
        "bot-core",
        "bot-store",
        "bot-policy",
        "bot-vault",
        "bot-desktop",
        "bot-browser",
        "bot-baizhi",
        "bot-brain",
        "bot-runtime",
    },
}


def strip_cfg_test_tail(lines):
    """裁剪文件尾部 `#[cfg(test)]` 模块，仅对生产源码做行数与函数门禁统计。"""
    for idx, line in enumerate(lines):
        if line.strip() == "#[cfg(test)]":
            return lines[:idx]
    return lines


def strip_comments_and_strings(line):
    """移除单行注释与简单双引号字符串，用于可靠统计花括号深度。"""
    out = []
    i = 0
    in_str = False
    n = len(line)
    while i < n:
        ch = line[i]
        if not in_str and ch == "/" and i + 1 < n and line[i + 1] == "/":
            break
        if ch == '"' and (i == 0 or line[i - 1] != "\\"):
            in_str = not in_str
            i += 1
            continue
        if not in_str:
            out.append(ch)
        i += 1
    return "".join(out)


def count_fn_params(sig_text):
    """统计函数签名中参数个数（忽略 self / &self / &mut self 与泛型尖括号内逗号）。"""
    start = sig_text.find("(")
    if start < 0:
        return 0
    depth = 0
    end = -1
    for i in range(start, len(sig_text)):
        c = sig_text[i]
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                end = i
                break
    if end < 0:
        return 0
    inner = sig_text[start + 1 : end].strip()
    if not inner:
        return 0
    parts = []
    cur = []
    d_paren = d_angle = d_brack = d_brace = 0
    for c in inner:
        if c == "(":
            d_paren += 1
        elif c == ")":
            d_paren -= 1
        elif c == "<":
            d_angle += 1
        elif c == ">":
            d_angle = max(0, d_angle - 1)
        elif c == "[":
            d_brack += 1
        elif c == "]":
            d_brack -= 1
        elif c == "{":
            d_brace += 1
        elif c == "}":
            d_brace -= 1
        if c == "," and d_paren == 0 and d_angle == 0 and d_brack == 0 and d_brace == 0:
            parts.append("".join(cur).strip())
            cur = []
        else:
            cur.append(c)
    tail = "".join(cur).strip()
    if tail:
        parts.append(tail)
    count = 0
    for p in parts:
        cleaned = re.sub(r"\s+", " ", p)
        if cleaned in ("self", "&self", "&mut self", "mut self") or cleaned.startswith("&'"):
            if "self" in cleaned and ":" not in cleaned:
                continue
        count += 1
    return count


def inspect_rust_functions(rel_path, prod_lines):
    """检查生产代码中每个函数体行数 <= 60 且参数数 <= 6。"""
    errors = []
    fn_pat = re.compile(
        r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+\"[^\"]+\"\s+)?fn\s+(\w+)"
    )
    i = 0
    n = len(prod_lines)
    while i < n:
        m = fn_pat.match(prod_lines[i])
        if not m:
            i += 1
            continue
        fn_name = m.group(1)
        start_line = i + 1
        sig_buf = []
        j = i
        found_body = False
        brace_depth = 0
        while j < n:
            clean = strip_comments_and_strings(prod_lines[j])
            sig_buf.append(clean)
            if "{" in clean:
                found_body = True
                brace_depth += clean.count("{") - clean.count("}")
                break
            if ";" in clean:
                # trait 声明或 extern FFI 声明（无函数体）
                break
            j += 1
        if not found_body:
            # 仍对 FFI/trait 签名检查参数（纯 Win32 ABI 声明文件 *ffi.rs 豁免参数上限）
            if not rel_path.endswith("ffi.rs"):
                p_cnt = count_fn_params(" ".join(sig_buf))
                if p_cnt > MAX_FN_PARAMS:
                    errors.append(
                        f"{rel_path}:{start_line}: fn {fn_name} 参数数 {p_cnt} > {MAX_FN_PARAMS}"
                    )
            i = j + 1
            continue

        p_cnt = count_fn_params(" ".join(sig_buf))
        if p_cnt > MAX_FN_PARAMS:
            errors.append(
                f"{rel_path}:{start_line}: fn {fn_name} 参数数 {p_cnt} > {MAX_FN_PARAMS}"
            )

        end_idx = j
        while brace_depth > 0 and end_idx + 1 < n:
            end_idx += 1
            clean = strip_comments_and_strings(prod_lines[end_idx])
            brace_depth += clean.count("{") - clean.count("}")

        fn_len = end_idx - i + 1
        if fn_len > MAX_FN_LINES:
            errors.append(
                f"{rel_path}:{start_line}: fn {fn_name} 长度 {fn_len} 行 > {MAX_FN_LINES}"
            )
        i = end_idx + 1
    return errors


def check_dag(errors):
    for crate_name, allowed in ALLOWED_INTERNAL_DEPS.items():
        toml_path = os.path.join(ROOT, "crates", crate_name, "Cargo.toml")
        if not os.path.exists(toml_path):
            errors.append(f"缺少 Crate 配置：{toml_path}")
            continue
        section = ""
        for raw in open(toml_path, encoding="utf-8"):
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            if line.startswith("["):
                section = line
                continue
            if section == "[dependencies]":
                m = re.match(r"^([a-zA-Z0-9_-]+)\s*=", line)
                if m:
                    dep = m.group(1)
                    if dep in ALLOWED_INTERNAL_DEPS and dep not in allowed:
                        errors.append(
                            f"DAG 违规：crates/{crate_name}/Cargo.toml 禁止依赖 {dep}（允许：{sorted(allowed)}）"
                        )


def check_unsafe_string_truncate(rel_path, prod_lines, errors):
    """禁止对文本变量直接调用 String::truncate(字节偏移)，防止多字节中文字符边界 panic。"""
    pat = re.compile(
        r"\b(stdout|stderr|haystack|text|content|body|output|summary|prompt|line)\w*\.truncate\s*\("
    )
    for idx, line in enumerate(prod_lines, 1):
        if line.strip().startswith("//"):
            continue
        if pat.search(line):
            errors.append(
                f"UTF-8 截断隐患：{rel_path}:{idx} 请使用 bot_core::truncate_utf8_bytes 替代直接 .truncate()"
            )


def check_sql_leak(rel_path, prod_lines, errors):
    if rel_path.startswith("crates/bot-store/"):
        return
    sql_re = re.compile(r'"[^"]*\b(SELECT\s+.+\s+FROM|INSERT\s+INTO|UPDATE\s+\w+\s+SET|DELETE\s+FROM)\b', re.I)
    for idx, line in enumerate(prod_lines, 1):
        stripped = line.strip()
        if stripped.startswith("//"):
            continue
        if sql_re.search(line):
            errors.append(f"SQL 泄漏违规：{rel_path}:{idx} 禁止在 bot-store 之外手写 SQL")


def check_assets(errors):
    assets_dir = os.path.join(ROOT, "crates", "bot-app", "assets")
    if not os.path.isdir(assets_dir):
        return
    for path in sorted(glob.glob(os.path.join(assets_dir, "**", "*"), recursive=True)):
        if not os.path.isfile(path):
            continue
        rel = os.path.relpath(path, ROOT).replace("\\", "/")
        text = open(path, encoding="utf-8").read()
        line_cnt = len(text.splitlines())
        if line_cnt > MAX_ASSET_LINES:
            errors.append(f"{rel}: 前端文件 {line_cnt} 行 > {MAX_ASSET_LINES}")
        if path.endswith("index.html"):
            for m in re.finditer(r"<script([^>]*)>([\s\S]*?)</script>", text, re.I):
                body = m.group(2).strip()
                if body:
                    errors.append(f"{rel}: 禁止在 index.html 中编写内联 <script> 逻辑块")


def check_tool_doc_sync(errors):
    tools_dir = os.path.join(ROOT, "crates", "bot-runtime", "src", "tools")
    doc_path = os.path.join(ROOT, "docs", "mcp-tools-and-api.md")
    if not (os.path.isdir(tools_dir) and os.path.isfile(doc_path)):
        return
    code_tools = set()
    for path in glob.glob(os.path.join(tools_dir, "*.rs")):
        text = open(path, encoding="utf-8").read()
        for m in re.finditer(r'name:\s*"(bzemp_[a-z0-9_]+)"', text):
            code_tools.add(m.group(1))
    if not code_tools:
        return
    doc_text = open(doc_path, encoding="utf-8").read()
    doc_tools = set(re.findall(r"\|\s*`(bzemp_[a-z0-9_]+)`\s*\|", doc_text))
    missing_in_doc = sorted(code_tools - doc_tools)
    missing_in_code = sorted(doc_tools - code_tools)
    if missing_in_doc:
        errors.append(f"工具文档不同步：代码已注册但文档缺失 {missing_in_doc}")
    if missing_in_code:
        errors.append(f"工具文档不同步：文档列出但代码未注册 {missing_in_code}")


def run_self_test():
    long_fn = ["fn too_long(a: i32) {"] + ["    let _x = a;"] * 65 + ["}"]
    errs = inspect_rust_functions("demo.rs", long_fn)
    assert any("长度" in e for e in errs), f"self-test failed: {errs}"
    many_args = ["fn too_many(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32) {}"]
    errs2 = inspect_rust_functions("demo.rs", many_args)
    assert any("参数数" in e for e in errs2), f"self-test failed: {errs2}"
    ok_fn = ["pub fn fine(&self, a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) {", "    let _ = a;", "}"]
    assert inspect_rust_functions("demo.rs", ok_fn) == []
    trunc_errs = []
    check_unsafe_string_truncate("demo.rs", ["    stdout.truncate(24_000);"], trunc_errs)
    assert len(trunc_errs) == 1, f"truncate self-test failed: {trunc_errs}"
    win_sql_errs = []
    check_sql_leak("crates/bot-store/src/repo/tasks.rs", ['    "SELECT id FROM tasks";'], win_sql_errs)
    assert win_sql_errs == [], f"bot-store sql self-test failed: {win_sql_errs}"
    print("check-arch.py self-test OK")


def main():
    if "--self-test" in sys.argv:
        run_self_test()
        return

    errors = []
    check_dag(errors)

    rs_files = sorted(glob.glob(os.path.join(ROOT, "crates", "*", "src", "**", "*.rs"), recursive=True))
    for path in rs_files:
        rel = os.path.relpath(path, ROOT).replace("\\", "/")
        raw_lines = open(path, encoding="utf-8").read().splitlines()
        prod_lines = strip_cfg_test_tail(raw_lines)
        limit = MAX_FFI_LINES if rel.endswith("win32/ffi.rs") else MAX_RS_LINES
        if len(prod_lines) > limit:
            errors.append(f"{rel}: 生产代码 {len(prod_lines)} 行 > 上限 {limit}")
        errors.extend(inspect_rust_functions(rel, prod_lines))
        check_sql_leak(rel, prod_lines, errors)
        check_unsafe_string_truncate(rel, prod_lines, errors)

    check_assets(errors)
    check_tool_doc_sync(errors)

    if errors:
        print(f"ARCH GATE FAILED ({len(errors)} 项违规):")
        for e in errors:
            print("  -", e)
        sys.exit(1)

    print(f"ARCH GATE OK: {len(rs_files)} 个生产 Rust 文件、10 Crate DAG、函数粒度、SQL 隔离与工具文档全部合规")


if __name__ == "__main__":
    main()
