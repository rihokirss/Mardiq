# The Mardiq handbook

A good document is as easy to edit as it is to read. This handbook is a working Markdown document. Click a sentence and try a small edit.

> [!TIP]
> Open your own document with **Ctrl+O** or drop a file on the window. Use reading styles to change the look of the entire page.

## Reading and navigation

The outline on the left takes you directly to a section. Turn on *focus mode* to give the page the whole window.

The two icons next to zoom on the status bar switch between continuous text and A4 pages with PDF headers, footers and page numbers. Press **F4**, click a paragraph, heading or table cell on the page and start typing. Pages reflow after each edit. **Ctrl+Enter** inserts a page break.

Page view uses the PDF settings saved in the document. Use continuous view to edit images and diagrams.

Choose **Reading styles → ITK · Seletuskiri** or select the same style when exporting a PDF (**Ctrl+P**). The report layout uses uppercase headings and justified paragraphs. Add a logo in the export dialog.

## Keyboard shortcuts

### Files and views

| Shortcut | Action |
| --- | --- |
| Ctrl+N · Ctrl+O | New document · open file |
| Ctrl+S or F2 | Save |
| Ctrl+Shift+S | Save a copy |
| Ctrl+P | Export PDF |
| F4 or Ctrl+E | Switch between reading and editing |
| Ctrl+Shift+M | Toggle Markdown source |
| F11 · F10 | Toggle focus mode · close the window |
| Ctrl++ · Ctrl+− · Ctrl+0 | Zoom in · zoom out · reset to 100% |
| Ctrl+F | Find in the document |
| F3 · Shift+F3 | Next · previous match |
| Enter · Shift+Enter | Next · previous match in the search field |
| Esc | Close a menu or dialog, clear a selection or exit focus mode |

### Text and objects

Drag across paragraphs, headings, lists and tables. **Ctrl+C** copies the selection as one piece of text. Drag within a table to select cells or beyond it to include the whole table. **Ctrl+A** selects the document body, excluding hidden PDF settings. **Ctrl+Shift+C** preserves the Markdown of the selected blocks, including image references and diagram source.

| Shortcut | Action |
| --- | --- |
| Ctrl+Z · Ctrl+Y or Ctrl+Shift+Z | Undo · redo |
| Ctrl+B · Ctrl+I · Ctrl+K | Bold · italic · link |
| Ctrl+Alt+1 through Ctrl+Alt+6 | Set heading level |
| Ctrl+Alt+0 | Convert to normal text |
| Enter | Start a paragraph, continue a list or repeat a heading level |
| Ctrl+Enter | Insert a page break |
| Backspace at paragraph start | Join with the paragraph above |
| Tab · Shift+Tab | Indent · outdent a list item |
| Ctrl+A | Select the entire document body |
| Ctrl+Shift+C | Copy a selection spanning multiple blocks as Markdown |
| Ctrl+C · Ctrl+X · Ctrl+V | Copy · cut · paste text, cells or an image |
| Shift+arrow in a table | Extend or shrink a cell selection |
| Delete | Clear selected cells or remove a selected object |
| Enter on a selected image or diagram | Open image settings or the diagram editor |

## Tables and objects

Click an object for its floating toolbar. **…** or a right-click opens more actions. To write between two tables, click the line that appears between them. The **+** beside the line offers other blocks.

Try selecting four cells above. Drag diagonally into the second row, or hold **Shift** and click the last cell. **Ctrl+C** copies spreadsheet data, including in reading view. Choose **… → Copy as Markdown** to keep formatting.

**Ctrl+V** pastes from the top left of the selection and grows the table as needed. **Ctrl+Z** undoes the entire paste. Hover over a row to insert a row below with **+** or remove the row with **−**.

## Contents and pages

Choose **Insert → Contents** to list the level 1–3 headings that follow the block. Click an entry to jump to it. The arrow on the right collapses the list. PDF export adds page numbers.

Choose **Insert → Page break** or press **Ctrl+Enter** to continue the paragraph on a new page. Inside a table this inserts a break after the table. In source view, place `<!-- toc -->` or `<!-- pagebreak -->` on a line of its own.

## Editing the page

Select a word to add **emphasis** or a link. Undo works across both views. Click a task to mark it complete.

- [ ] Open the style gallery
- [ ] Try a dark reading style
- [x] Open the handbook

## Code and diagrams

Guides can include code samples, equations and Mermaid diagrams.

~~~rust
fn main() {
    println!("Hello, Mardiq!");
}
~~~

Choose **Insert → Diagram** or double-click the flowchart below. Add a shape from the toolbar and drag it into position. Drag the selected shape’s blue dot to another shape to connect them.

Click a shape or connector to open its floating toolbar. Edit the label, change the shape or delete the selection. For connectors, choose a solid or dashed line with arrows at either end, both ends or neither. You can also reverse the direction, adjust the colour and thickness, and switch between straight, curved and right-angle paths. Choose **Apply** to update the document.

The canvas edits basic Mermaid flowcharts. Use source and preview for more complex diagrams. Mardiq saves shape positions and connector paths in Mermaid comments. Other viewers may lay out the graph automatically.

~~~mermaid
flowchart LR
  A[Read] --> B[Edit] --> C[Save]
~~~

$$E = mc^2$$
