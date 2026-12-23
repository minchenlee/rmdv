# Obsidian vaults

## wikilinks
`````md
[[Note]], [[Note#Part|here]] and [[#Local]]
`````
`````expect
p [Note](wiki:Note), [here](wiki:Note#Part) and [Local](wiki:#Local)
`````

## wikilink with alias in a table
`````md
| A |
|---|
| [[Note\|alias]] |
`````
`````expect
table -
  A
  [alias](wiki:Note)
`````

## embedded image with a width
`````md
![[pic.png|300]]
`````
`````expect
img wiki:pic.png "pic.png" w=300
`````

## embedded image with width and height
`````md
![[pic.png|300x200]]
`````
`````expect
img wiki:pic.png "pic.png" w=300
`````

## Markdown image with a width
`````md
![Cat|250](cat.png)

![250](dog.png)
`````
`````expect
img cat.png "Cat" w=250
img dog.png "" w=250
`````

## embedded image in a table
`````md
| Shot |
|---|
| ![[a.png\|80]] |
`````
`````expect
table -
  Shot
  ![a.png](wiki:a.png) w=80
`````

## highlight
`````md
A ==key **idea**== here
`````
`````expect
p A <mark>key <b>idea</b></mark> here
`````

## callout with title, folded, nested
`````md
> [!tip]- Read *this*
> Body
>
> > [!note] Inner
> > More
`````
`````expect
callout tip folded "Read <em>this</em>"
  p Body
  callout note "Inner"
    p More
`````

## comment
`````md
Shown %%hidden%% text.

%%
Whole hidden
block
%%

End.
`````
`````expect
p Shown  text.
p End.
`````

## a lone percent pair stays
`````md
Use 100%% cotton.
`````
`````expect
p Use 100%% cotton.
`````

## comments in code stay
`````md
`%%a%%`

```
%% b %%
```
`````
`````expect
p `%%a%%`
code
  %% b %%
`````

## block id
`````md
A paragraph. ^abc123
`````
`````expect
p A paragraph.
`````

## tags
`````md
#project/rmdv and #todo
`````
`````expect
p #project/rmdv and #todo
`````

## custom task states
`````md
- [/] half
- [-] dropped
- [>] moved
- [!] urgent
`````
`````expect
ul
  - [ ] p half
  - [x] p <s>dropped</s>
  - [ ] p moved
  - [ ] p urgent
`````

## properties
`````md
---
tags: [a, b]
---
Text
`````
`````expect
p Text
`````

## inline footnote
`````md
Claim.^[The source.]
`````
`````expect
p Claim.[[1]](#^1)
callout footnote "1"
  p The source.
`````

## note embed
`````md
![[Other note]]
`````
`````expect
embed Other note
`````

## math block inside a callout
`````md
> [!example] Sum
> $$
> a+b
> $$
`````
`````expect
callout example "Sum"
  math a+b
`````

## mermaid
`````md
```mermaid
graph TD; A-->B
```
`````
`````expect
mermaid graph TD; A-->B
`````

## external link with a bare URL beside Chinese
`````md
請看https://example.com/文章，然後回來。
`````
`````expect
p 請看[https://example.com/文章](https://example.com/文章)，然後回來。
`````
