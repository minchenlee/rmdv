<h1 align="center">tool</h1>

tool [options] <file>
=====================

[![Build](https://example.com/badge.svg)](https://example.com/ci) [![License](https://example.com/mit.svg)](LICENSE)

A small *fast* converter. It reads `stdin`, writes `stdout` & exits with 0/1.
Works on Linux, macOS (>= 13) and Windows < 11.

## Install

1. Download it from <https://example.com/releases>.
2. Run `sudo install -m 755 tool /usr/local/bin`, or use `~/bin`.
3. Check with ``echo `tool -V` ``.

### Options

| Flag | Default | Meaning |
|:-----|--------:|---------|
| `-n` | 10 | Rows, `a\|b` too |
| `--all` | *off* | See [below][more] |

* Arrays: use `a[0]` or a[0] or [a, b][1].
* Globs: src/*.rs and target/**.
* Prices are $1 and $2; C:\temp\new is a path.

+ A list with plus
+ And ~~struck~~ or ~single~ text

Hard break with two spaces  
and with a backslash\
end. AT&T, &copy; 2026, 5 &lt; 6, R&D; &nbsp;x.

***

[more]: https://example.com/more "More"

Read the [guide][more], the [api](https://example.com/api "API docs") or [more].
Setext two
----------
Done. #hash! 1) not a list - really.
