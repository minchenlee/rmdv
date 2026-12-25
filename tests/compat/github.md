# GitHub, GitLab and README conventions

## table column alignment
`````md
| Item | Qty | Price |
|:-----|:---:|------:|
| Pen | 2 | 1.50 |
`````
`````expect
table l c r
  Item | Qty | Price
  Pen | 2 | 1.50
`````

## table with a short and a long row
`````md
| A | B |
|---|---|
| 1 |
| 1 | 2 | 3 |
`````
`````expect
table - -
  A | B
  1 | 
  1 | 2
`````

## escaped pipe and code in a cell
`````md
| Op | Use |
|---|---|
| `a \| b` | x \| y |
`````
`````expect
table - -
  Op | Use
  `a | b` | x | y
`````

## line break inside a cell
`````md
| A |
|---|
| one<br>two<br/>three |
`````
`````expect
table -
  A
  one⏎two⏎three
`````

## image inside a table cell
`````md
| Before | After |
|---|---|
| ![old](old.png) | ![new](new.png) |
`````
`````expect
table - -
  Before | After
  ![old](old.png) | ![new](new.png)
`````

## badge inside a table cell
`````md
| Name | Status |
|---|---|
| core | [![ok](ok.svg)](https://ci.example) passing |
`````
`````expect
table - -
  Name | Status
  core | ![ok](ok.svg)->https://ci.example passing
`````

## bare URL
`````md
See https://example.com/a_b_c?x=1&y=2 for more.
`````
`````expect
p See [https://example.com/a_b_c?x=1&y=2](https://example.com/a_b_c?x=1&y=2) for more.
`````

## bare URL punctuation
`````md
(https://example.com/a), https://example.com/b. **https://example.com/c** www.example.org!
`````
`````expect
p ([https://example.com/a](https://example.com/a)), [https://example.com/b](https://example.com/b). <b>[https://example.com/c](https://example.com/c)</b> [www.example.org](https://www.example.org)!
`````

## bare URL keeps its dashes and dots
`````md
https://example.com/a--b/c...d
`````
`````expect
p [https://example.com/a--b/c...d](https://example.com/a--b/c...d)
`````

## URL with balanced parentheses
`````md
https://en.wikipedia.org/wiki/Rust_(language) is it.
`````
`````expect
p [https://en.wikipedia.org/wiki/Rust_(language)](https://en.wikipedia.org/wiki/Rust_(language)) is it.
`````

## URLs in code stay code
`````md
Run `curl https://example.com`.

```
https://example.com
```
`````
`````expect
p Run `curl https://example.com`.
code
  https://example.com
`````

## autolink in angle brackets
`````md
<https://example.com> and <me@example.com>
`````
`````expect
p [https://example.com](https://example.com) and [me@example.com](mailto:me@example.com)
`````

## ordered list that starts at 5
`````md
5. five
6. six
`````
`````expect
ol 5
  - p five
  - p six
`````

## numbering continues after a code block
`````md
1. one

```sh
ls
```

2. two
`````
`````expect
ol 1
  - p one
code sh
  ls
ol 2
  - p two
`````

## nested task list
`````md
- [x] done
  - [ ] open
- [ ] later
`````
`````expect
ul
  - [x] p done
    ul
      - [ ] p open
  - [ ] p later
`````

## alert
`````md
> [!WARNING]
> Mind the gap.
`````
`````expect
callout warning ""
  p Mind the gap.
`````

## details block
`````md
<details>
<summary>More <b>info</b></summary>

Hidden *text*.

</details>
`````
`````expect
callout details folded "More <b>info</b>"
  p Hidden <em>text</em>.
`````

## footnote
`````md
A claim.[^1]

[^1]: The source.
`````
`````expect
p A claim.[[1]](#^1)
callout footnote "1"
  p The source.
`````

## keyboard keys
`````md
Press <kbd>Ctrl</kbd>+<kbd>C</kbd>.
`````
`````expect
p Press <kbd>Ctrl</kbd>+<kbd>C</kbd>.
`````

## subscript and superscript
`````md
H<sub>2</sub>O and x<sup>2</sup>
`````
`````expect
p H<sub>2</sub>O and x<sup>2</sup>
`````

## centered logo block
`````md
<p align="center">
  <a href="https://example.com"><img src="logo.png" alt="Logo" width="120"></a>
</p>

Text.
`````
`````expect
img logo.png "Logo" w=120 ->https://example.com
p Text.
`````

## centered heading and links
`````md
<h1 align="center">Project</h1>
<div align="center">
  <strong>Fast</strong> and <a href="https://example.com">small</a>
</div>
`````
`````expect
h1 Project
p <b>Fast</b> and [small](https://example.com)
`````

## HTML table
`````md
<table>
  <tr><th>Name</th><th align="right">Size</th></tr>
  <tr><td>a.txt</td><td align="right">12&nbsp;KB</td></tr>
  <tr><td><code>b</code></td><td align="right"><b>3</b> KB</td></tr>
</table>
`````
`````expect
table - r
  Name | Size
  a.txt | 12 KB
  `b` | <b>3</b> KB
`````

## HTML table with Markdown in its cells
`````md
<table>
<tr>
<td>

**bold** text

</td>
<td>

![shot](shot.png)

</td>
</tr>
</table>
`````
`````expect
table - -
   | 
  <b>bold</b> text | ![shot](shot.png)
`````

## HTML list
`````md
<ul>
  <li>one</li>
  <li>two <em>x</em></li>
</ul>
`````
`````expect
ul
  - p one
  - p two <em>x</em>
`````

## HTML ordered list with a nested list
`````md
<ol start="3">
<li>three
<ul><li>inner</li></ul>
</li>
<li>four</li>
</ol>
`````
`````expect
ol 3
  - p three
    ul
      - p inner
  - p four
`````

## HTML code block
`````md
<pre><code class="language-js">if (a &lt; b) {
  run();
}</code></pre>
`````
`````expect
code js
  if (a < b) {
    run();
  }
`````

## HTML quote and rule
`````md
<blockquote>Quoted <i>line</i></blockquote>
<hr>
`````
`````expect
quote
  p Quoted <em>line</em>
hr
`````

## style, script and comments show nothing
`````md
<style>
.a { color: red }
</style>

<script>alert(1)</script>

<!-- note -->

Text <!-- hidden --> here.
`````
`````expect
p Text  here.
`````

## inline image tag
`````md
Logo <img src="a.png" alt="A" width="20"> here
`````
`````expect
p Logo 
img a.png "A" w=20
p  here
`````

## image between text
`````md
Before ![pic](p.png) after.
`````
`````expect
p Before 
img p.png "pic"
p  after.
`````

## math fence
`````md
```math
x^2
```
`````
`````expect
math x^2
`````

## escaped Markdown inside HTML tags
`````md
<span>5 * 3 < 20 & done</span>
`````
`````expect
p 5 * 3 < 20 & done
`````

## picture element
`````md
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="dark.png">
  <img alt="Shot" src="light.png">
</picture>
`````
`````expect
img light.png "Shot"
`````

## emoji shortcode
`````md
Done :white_check_mark: at 10:30:00
`````
`````expect
p Done ✅ at 10:30:00
`````
