# Typora, Bear, Logseq, Joplin, Apple Notes and AI chat exports

## Typora image zoom tag
`````md
<img src="assets/a.png" alt="A" style="zoom:50%;" />
`````
`````expect
img assets/a.png "A"
`````

## Typora mark, underline and sub tags
`````md
<mark>Marked</mark> <u>under</u> H~2~O
`````
`````expect
p <mark>Marked</mark> <u>under</u> H<sub>2</sub>O
`````

## Typora font color tag
`````md
<font color='red'>Red</font> text
`````
`````expect
p Red text
`````

## image path with spaces
`````md
![shot](my shot.png)

[doc](My Notes.md)
`````
`````expect
img my shot.png "shot"
p [doc](My Notes.md)
`````

## Bear image with a size comment
`````md
![](pic.png)<!-- {"width":300} -->
`````
`````expect
img pic.png "" w=300
`````

## Bear underline and highlight
`````md
==marked== and ~~gone~~
`````
`````expect
p <mark>marked</mark> and <s>gone</s>
`````

## Logseq block properties
`````md
- First
  id:: 64f0c1e2-1111-4222-8333-abcdefabcdef
  collapsed:: true
	- Child
- Second
`````
`````expect
ul
  - p First
    ul
      - p Child
  - p Second
`````

## Logseq image size
`````md
![image.png](../assets/image.png){:height 200, :width 400}
`````
`````expect
img ../assets/image.png "image.png" w=400
`````

## Joplin resource image
`````md
<img src=":/0123456789abcdef0123456789abcdef" alt="x" width="320" height="200" class="jop-noMdConv">
`````
`````expect
img :/0123456789abcdef0123456789abcdef "x" w=320
`````

## AI chat inline math
`````md
The slope \( m = \frac{dy}{dx} \) at \(x\).
`````
`````expect
p The slope $m = \frac{dy}{dx}$ at $x$.
`````

## AI chat display math
`````md
So:

\[
a^2 + b^2 = c^2
\]

Done.
`````
`````expect
p So:
math a^2 + b^2 = c^2
p Done.
`````

## AI chat display math in a list
`````md
1. Step

   \[ x = \frac{1}{2} \]

2. Next
`````
`````expect
ol 1
  - p Step
    math x = \frac{1}{2}
  - p Next
`````

## escaped brackets stay text
`````md
See \[1\] and f\(not math here\).

\[draft\]
`````
`````expect
p See [1] and f(not math here).
p [draft]
`````

## TeX delimiters in code stay code
`````md
`\(x\)` 

```tex
\[ x^2 \]
```
`````
`````expect
p `\(x\)`
code tex
  \[ x^2 \]
`````

## Mermaid fence with another case
`````md
```Mermaid
graph TD; A-->B
```
`````
`````expect
mermaid graph TD; A-->B
`````

## Pandoc fence attributes
`````md
```{.python .numberLines}
x = 1
```
`````
`````expect
code python
  x = 1
`````

## Windows line endings
`````md crlf
# Title

| A | B |
|:-:|--:|
| 1 | 2 |

$$
x^2
$$
`````
`````expect
h1 Title
table c r
  A | B
  1 | 2
math x^2
`````

## setext heading, hard break and entity
`````md
Title
=====

one  
two &copy; &mdash; three
`````
`````expect
h1 Title
p one⏎two © — three
`````

## Chinese bold against punctuation
`````md
這是**「重點」**的說明，以及**（備註）**。
`````
`````expect
p 這是<b>「重點」</b>的說明，以及<b>（備註）</b>。
`````

## prices are not math
`````md
It costs $5 and then $10 more.
`````
`````expect
p It costs $5 and then $10 more.
`````

## Google Docs escaped punctuation
`````md
1\. Not a list \- just \*text\* \#1
`````
`````expect
p 1. Not a list - just *text* #1
`````

## HTML line in the middle of a paragraph
`````md
First line
<b>second</b> line
`````
`````expect
p First line⏎<b>second</b> line
`````

## unclosed and crossed tags
`````md
**a <u>b** c</u> d

<u>open to the end
`````
`````expect
p <b>a <u>b</u></b> c d
p <u>open to the end</u>
`````
