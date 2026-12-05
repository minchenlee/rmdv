#!/usr/bin/env python3
"""Write the shared benchmark documents: 10k, 100k and 1M characters.

Only Markdown both apps render natively: headings, paragraphs with inline
styles and links, lists, block quotes, fenced code and pipe tables. No
Mermaid, math or images, so neither app is timed on a feature the other
lacks. Output is deterministic (fixed seed) so runs compare across machines.
"""
import random
import sys
from pathlib import Path

WORDS = (
    "the quick brown fox jumps over lazy dog markdown viewer editor render "
    "scroll latency frame window memory parse layout text glyph cache block "
    "paragraph table code list quote heading link inline style native fast"
).split()


def sentence(rng):
    words = [rng.choice(WORDS) for _ in range(rng.randint(8, 18))]
    # Style distinct words so markers never nest.
    i, j, k, m = rng.sample(range(len(words)), 4)
    words[i] = f"**{words[i]}**"
    words[j] = f"*{words[j]}*"
    if rng.random() < 0.3:
        words[k] = f"`{words[k]}`"
    if rng.random() < 0.2:
        words[m] = f"[{words[m]}](https://example.com/{words[m]})"
    s = " ".join(words)
    return s[0].upper() + s[1:] + "."


def section(rng, n):
    out = [f"## Section {n}\n"]
    for _ in range(rng.randint(2, 4)):
        out.append(" ".join(sentence(rng) for _ in range(rng.randint(2, 5))) + "\n")
    kind = n % 5
    if kind == 0:
        out.append("\n".join(f"- {sentence(rng)}" for _ in range(rng.randint(3, 6))) + "\n")
    elif kind == 1:
        out.append("```rust\nfn render(doc: &Doc) -> Frame {\n    let blocks = doc.visible();\n"
                   "    blocks.iter().map(layout).collect()\n}\n```\n")
    elif kind == 2:
        rows = ["| Name | Value | Note |", "| --- | ---: | --- |"]
        for r in range(rng.randint(3, 6)):
            rows.append(f"| {rng.choice(WORDS)} | {rng.randint(1, 9999)} | {rng.choice(WORDS)} {rng.choice(WORDS)} |")
        out.append("\n".join(rows) + "\n")
    elif kind == 3:
        out.append("> " + sentence(rng) + "\n")
    else:
        out.append("\n".join(f"{i + 1}. {sentence(rng)}" for i in range(rng.randint(3, 5))) + "\n")
    return "\n".join(out) + "\n"


def build(target):
    rng = random.Random(42)
    parts = ["# Benchmark document\n\n"]
    size = len(parts[0])
    n = 1
    while size < target:
        s = section(rng, n)
        parts.append(s)
        size += len(s)
        n += 1
    return "".join(parts)


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures")
    out.mkdir(parents=True, exist_ok=True)
    for name, target in (("doc-10k", 10_000), ("doc-100k", 100_000), ("doc-1m", 1_000_000)):
        text = build(target)
        (out / f"{name}.md").write_text(text, encoding="utf-8")
        print(f"{name}.md  {len(text):>9,} chars  {text.count(chr(10)):>6,} lines")


if __name__ == "__main__":
    main()
