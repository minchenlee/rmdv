# Notion exports

## page link with encoded path
`````md
[Meeting](Meeting%201a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d.md)
`````
`````expect
p [Meeting](Meeting%201a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d.md)
`````

## callout
`````md
<aside>
💡 Remember **this**.

- one

</aside>
`````
`````expect
callout aside ""
  p 💡 Remember <b>this</b>.
  ul
    - p one
`````

## callout with an icon image
`````md
<aside>
<img src="https://www.notion.so/icons/light-bulb_gray.svg" alt="icon" width="40px" />

Body text.

</aside>
`````
`````expect
callout aside ""
  img https://www.notion.so/icons/light-bulb_gray.svg "icon" w=40
  p Body text.
`````

## toggle as a list item
`````md
- Toggle title
    
    Hidden paragraph.
    
    ```python
    x = 1
    ```
    
- Next
`````
`````expect
ul
  - p Toggle title
    p Hidden paragraph.
    code python
      x = 1
  - p Next
`````

## toggle as details
`````md
<details>
<summary>Toggle</summary>

- a
- b

</details>
`````
`````expect
callout details folded "Toggle"
  ul
    - p a
    - p b
`````

## to-do with two spaces
`````md
- [ ]  Call
- [x]  Mail
`````
`````expect
ul
  - [ ] p Call
  - [x] p Mail
`````

## numbered list split by an image
`````md
1. First
    
    ![Untitled](Page%20abc/Untitled.png)
    
2. Second
`````
`````expect
ol 1
  - p First
    img Page%20abc/Untitled.png "Untitled"
  - p Second
`````

## equations
`````md
Energy $E=mc^2$ is

$$
\int_0^1 x\,dx
$$
`````
`````expect
p Energy $E=mc^2$ is
math \int_0^1 x\,dx
`````

## equation in a table cell
`````md
| Name | Formula |
| --- | --- |
| Area | $$\pi r^2$$ |
`````
`````expect
table - -
  Name | Formula
  Area | $\pi r^2$
`````

## database table with links
`````md
| Name | Tags | Date |
| --- | --- | --- |
| [Task A](Task%20A.md) | work, home | October 1, 2026 |
`````
`````expect
table - - -
  Name | Tags | Date
  [Task A](Task%20A.md) | work, home | October 1, 2026
`````

## underline
`````md
<u>Underlined</u> text
`````
`````expect
p <u>Underlined</u> text
`````

## colored text keeps its words
`````md
<span style="color:red">Red **bold**</span> plain
`````
`````expect
p Red <b>bold</b> plain
`````

## bookmark
`````md
[https://example.com/a](https://example.com/a)
`````
`````expect
p [https://example.com/a](https://example.com/a)
`````

## bold with trailing space
`````md
**Note: **read this
`````
`````expect
p <b>Note: </b>read this
`````

## HTML table with header row
`````md
<table header-row="true">
<tr>
<td>A</td>
<td>B</td>
</tr>
<tr>
<td>1</td>
<td>**2**</td>
</tr>
</table>
`````
`````expect
table - -
  A | B
  1 | <b>2</b>
`````

## columns
`````md
<columns>
<column>
Left
</column>
<column>
Right
</column>
</columns>
`````
`````expect
p Left
p Right
`````
