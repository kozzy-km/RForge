#!/usr/bin/env python3
"""Comment/string-aware Rust delimiter balance check.

Not a type checker -- there is no cargo/rustc in this sandbox, so CI is the
first real compile. This catches the unbalanced brace/paren a patch script
can introduce, which is the failure mode that wastes a 25-minute CI run.
"""
import sys


def strip(src):
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c == '/' and i + 1 < n and src[i + 1] == '/':
            j = src.find('\n', i)
            i = n if j < 0 else j
            continue
        if c == '/' and i + 1 < n and src[i + 1] == '*':
            depth = 1
            i += 2
            while i < n and depth:
                if src[i] == '/' and i + 1 < n and src[i + 1] == '*':
                    depth += 1
                    i += 2
                elif src[i] == '*' and i + 1 < n and src[i + 1] == '/':
                    depth -= 1
                    i += 2
                else:
                    i += 1
            continue
        # Raw strings: r"...", r#"..."#, br##"..."##. Their bodies are opaque,
        # and Luau snippets embedded in tests are full of braces -- without this
        # the checker reports a phantom unclosed brace and a real one hides.
        if c in 'rb' and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == '_')):
            j = i
            if src[j] == 'b':
                j += 1
            if j < n and src[j] == 'r':
                k = j + 1
                hashes = 0
                while k < n and src[k] == '#':
                    hashes += 1
                    k += 1
                if k < n and src[k] == '"':
                    close = '"' + '#' * hashes
                    end = src.find(close, k + 1)
                    i = n if end < 0 else end + len(close)
                    out.append('""')
                    continue
        if c == '"':
            i += 1
            while i < n:
                if src[i] == '\\':
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            out.append('""')
            continue
        if c == "'":
            # char literal or lifetime
            j = i + 1
            if j < n and src[j] == '\\':
                k = j + 2
                while k < n and src[k] != "'":
                    k += 1
                if k < n:
                    out.append("'x'")
                    i = k + 1
                    continue
            if j + 1 < n and src[j + 1] == "'":
                out.append("'x'")
                i = j + 2
                continue
            out.append(c)
            i += 1
            continue
        out.append(c)
        i += 1
    return ''.join(out)


def check(path):
    src = open(path, encoding='utf-8').read()
    code = strip(src)
    pairs = {')': '(', ']': '[', '}': '{'}
    stack = []
    line = 1
    for ch in code:
        if ch == '\n':
            line += 1
        elif ch in '([{':
            stack.append((ch, line))
        elif ch in ')]}':
            if not stack:
                return f"line {line}: unexpected '{ch}'"
            open_ch, open_line = stack.pop()
            if open_ch != pairs[ch]:
                return f"line {line}: '{ch}' closes '{open_ch}' opened at line {open_line}"
    if stack:
        ch, ln = stack[-1]
        return f"unclosed '{ch}' opened at line {ln}"
    return None


def main():
    bad = 0
    for path in sys.argv[1:]:
        err = check(path)
        if err:
            print(f"FAIL {path}: {err}")
            bad += 1
        else:
            print(f"ok   {path}")
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
