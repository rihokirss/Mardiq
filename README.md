# Mardiq

Mardiq is a native Rust Markdown reader and editor for Windows 11 x64 and Linux x86-64. Open a Markdown file, edit its formatted text, or switch to source. The six reading styles, visual theme editor, equation renderer and Mermaid renderer work offline. The interface supports Estonian and English.

You can also open Markdown files from [SuperCommander](https://github.com/rihokirss/SuperCommander), a dual-pane file manager for Windows. [Set up the integration](#supercommander) to read with F3 and edit with F4.

**[Download for Windows x64](https://github.com/rihokirss/Mardiq/releases/latest/download/Mardiq-setup-x64.exe)** · [Portable executable](https://github.com/rihokirss/Mardiq/releases/latest/download/mardiq.exe) · [Release notes](https://github.com/rihokirss/Mardiq/releases/latest)

**[Linux AppImage](https://github.com/rihokirss/Mardiq/releases/latest/download/Mardiq-x86_64.AppImage)** · [Debian / Ubuntu package](https://github.com/rihokirss/Mardiq/releases/latest/download/mardiq_amd64.deb)

## Screenshots

![Mardiq editing the handbook with the document outline, formatting ribbon, tip and keyboard shortcut table](docs/screenshots/document.png)

| Reading in dark mode | Searching Markdown source | Choosing a reading style |
| --- | --- | --- |
| [![Rust code, a Mermaid flowchart and an equation](docs/screenshots/reading.png)](docs/screenshots/reading.png) | [![Markdown source with a highlighted search result](docs/screenshots/source.png)](docs/screenshots/source.png) | [![The six reading styles alongside the handbook](docs/screenshots/styles.png)](docs/screenshots/styles.png) |

## Run

**Linux** requires an x86-64 desktop with glibc 2.35 or later, OpenGL and X11 or Wayland. Download the AppImage, then run `chmod +x Mardiq-x86_64.AppImage` and `./Mardiq-x86_64.AppImage`. Without FUSE use `./Mardiq-x86_64.AppImage --appimage-extract-and-run`. On Debian or Ubuntu, `sudo apt install ./mardiq_amd64.deb` installs the app, launcher and Markdown file association. To update on Debian or Ubuntu, download the latest `mardiq_amd64.deb` and run the same command again. The package does not add an APT repository. For AppImage, replace the previous file with the new release and make it executable.

**Windows** users can run **mardiq.exe** directly or use **Mardiq-setup-x64.exe** to register `.md` and `.markdown` files. The finish page offers to open Mardiq in Windows Default apps if either file type still needs to be assigned to Mardiq.

Starting without a file opens an editable handbook. Drop a Markdown file on the window to open it. The window reopens at the size and position where it was closed, and each file reopens at the place where it was last read. The three-dot menu contains New document, recent files, Save a copy and language.

One bar holds the document name, the Document/Source switch, Save, reading view, find, focus and reading styles. Existing files open in reading view, which hides the formatting ribbon and ignores typing. Select **Edit** or press F4 to edit. Find is case-insensitive, marks every match in both views and steps through them with Enter and Shift+Enter.

Use the **−** and **+** buttons in the status bar or hold Ctrl while scrolling to zoom. Click the percentage to reset to 100%. Mardiq remembers your zoom level. The appearance switch offers System, Light and Dark. Each mode remembers its own reading style. The window title bar, menus, dialogs, code colours, diagrams and the document follow the active palette.

The formatting ribbon provides paragraph and H1–H6 previews, bold, italic, strikethrough, inline code, links, lists, quotations, tables, images, footnotes, callouts, equations and Mermaid diagrams. Double-click a formula or diagram to open its editor. In Reading styles, duplicate a preset to customize it, or import/export a versioned theme file.

| Shortcut | Action |
| --- | --- |
| Ctrl+O / Ctrl+N | Open / new document |
| Ctrl+S / Ctrl+Shift+S | Save / save a copy |
| Ctrl+P | Export PDF |
| Ctrl+Enter | Insert a page break |
| Ctrl+A | Select the entire document body |
| Ctrl+C / Ctrl+Shift+C | Copy a multi-block selection as text / Markdown |
| Shift+arrows in a table | Extend the cell selection |
| Tab / Shift+Tab | Indent / outdent a list item |
| Ctrl+V | Paste text or a clipboard image |
| Ctrl+Shift+M | Switch between document and source |
| Ctrl+B / Ctrl+I / Ctrl+K | Bold / italic / link |
| Ctrl+Alt+0 through 6 | Paragraph or heading level |
| F4 or Ctrl+E | Switch between reading and editing |
| Ctrl+plus / Ctrl+minus / Ctrl+0 | Zoom in / out / reset |
| Ctrl+F | Find in the document |
| Enter / Shift+Enter, F3 / Shift+F3 | Next / previous match |
| Backspace at the start of a paragraph | Join it to the paragraph above |
| Ctrl+Z / Ctrl+Y | Undo / redo in either view |
| F11 / F10 | Focus mode / close |

## ITK report style

From Mardiq 0.2.12, choose **Reading styles → ITK · Seletuskiri** or select it under **Style** in the PDF export dialog (**Ctrl+P**). The report layout uses uppercase headings and justified paragraphs. Add your own logo in the export dialog. To save the style in a Markdown document, set `pdf-style: "ITK · Seletuskiri"` in its YAML front matter.

For older versions with theme import, download [ITK.mardiq-theme.json](https://github.com/rihokirss/Mardiq/releases/download/v0.2.12/ITK.mardiq-theme.json) and choose **Reading styles → Import a style**.

## Page view

The two icons next to zoom on the status bar switch between continuous text and A4 pages. Page view uses the PDF layout engine and the document’s saved print settings. It shows headers, footers, automatic page breaks and page numbers. Press **F4** to switch between reading and editing. Click a heading, paragraph or table cell to type directly on the page. Pages reflow in the background. Use continuous view for image, diagram and other object tools.

![Editing text and tables on an A4 page](docs/screenshots/page-view.png)

## Editing objects

Drag across paragraphs, headings, lists and tables in either reading or editing mode. The selection stays anchored while scrolling. Dragging within a table selects cells, while dragging out of it includes the whole table. **Ctrl+A** selects the document body without hidden PDF settings. **Ctrl+Shift+C** keeps the Markdown of the selected blocks, including image references and diagram source.

Try the [sample document in Estonian](docs/proovileht.md) with adjacent tables, a live table of contents and a flowchart.

- Select a block for its floating toolbar. Right-click or choose **…** to copy Markdown, duplicate the block, insert adjacent paragraphs or remove it. Click the line between blocks to type there, or use its **+** to insert another block. Click **Block quote** again to return quoted text to a paragraph.
- Press **Enter** in a numbered list to continue with the next number, even while the new item is empty.
- Choose **List → Task list** for Markdown tasks (`- [ ]` and `- [x]`). Choose **Insert → Checkbox** for a single `☐` inside text or a table cell. Click a box in edit mode to toggle it. Other viewers may display inline boxes as plain characters.
- Hover over a table row and click **+** on the right to insert a row below, or **−** to remove the highlighted row. The only remaining row is protected. Click a cell for row and column tools. Open **…** for **Header row** and table deletion. Drag across cells or Shift-click to select a rectangle. Ctrl+C copies tab-separated data in either mode. Ctrl+X cuts and Delete clears the contents. Pasting spreadsheet data with Ctrl+V grows the table as needed. Use Ctrl+Z to undo. A headerless table keeps its first data row and the Markdown separator. Mardiq adds `<!-- table-no-header -->` immediately above it. Other viewers may style the first row as a header.
- Pasting a bitmap saves a PNG in the document's `images` folder. Save new documents first and keep the folder with the Markdown file. Undo removes the link and leaves the image on disk.
- Click a standalone image to select it. Drag the blue corner handle to resize it proportionally. Press **Delete** to remove the selected image from the document or **Esc** to deselect it. Double-click the image for alignment, wrapping and exact width. A left or right image can wrap the next ordinary paragraph in the editor and exported PDF. The layout is stored in a comment such as `<!-- image: left 38 wrap -->` above the image, where 38 is the width in percent.

## Contents, page breaks and diagrams

**Insert → Contents** creates a collapsible list of the following level 1–3 headings. Click a heading to jump there. **Insert → Page break** or Ctrl+Enter splits a paragraph or adds a break after a whole table. The corresponding source lines are `<!-- toc -->` and `<!-- pagebreak -->`.

Choose **Insert → Diagram** or double-click a Mermaid flowchart. Drag shapes into place and drag the blue dot from one shape to another to connect them. Click a shape or connector to open a floating toolbar beside it. Edit labels, switch shapes or adjust a line’s arrowheads, direction, colour, thickness and dash style. Choose a straight, curved or right-angle path.

The canvas supports basic Mermaid flowcharts. More complex diagrams open in source and preview. Mardiq stores shape positions and connector paths in Mermaid comments to preserve the layout in the editor and PDF. Other viewers can lay out the graph automatically.

![Editing the sample approval flowchart with the floating connector toolbar](docs/screenshots/diagram-editor.png)

## Heading numbering

In edit mode, open the **Normal text / Heading** menu on the formatting ribbon. Under **Numbering**, choose the levels to include. For example, **H2–H5** leaves H1 titles and H6 subheadings unnumbered. Choose **Off** to remove automatic numbering.

Press **Enter** in a heading to continue at the same level. Choose **Normal text** or press **Ctrl+Alt+0** to return to a paragraph. In body text, pressing **Enter** twice leaves an editable blank paragraph. Other Markdown viewers may collapse extra blank lines.

Numbers follow the current heading order in the document, outline and exported PDF. The Markdown stores only the setting (`heading-numbering: 2-5` in the YAML header). When you enable numbering, you can convert matching hand-typed prefixes in one undoable edit. Check headings with other manual numbers separately. Headings before the contents marker or on a designated cover are excluded.

## PDF export

Choose **Export PDF** from the three-dot menu or press **Ctrl+P**. Choose a style and layout, edit the two header fields and three footer fields, and set each field's alignment independently. Save the A4 PDF. The export uses the current document, including unsaved edits. Dark styles also print a dark background.

In editing mode, **Save settings in document** adds the settings to the Markdown buffer. Save the Markdown file with **Ctrl+S** to keep them. To preserve other YAML fields or comments, edit the settings directly in Source view. A document can start with this example.

```markdown
---
pdf-style: "Stuudio"
pdf-layout: report
pdf-cover: true
header-left: "Example project\nDesign team"
header-right: "Revision 03"
header-right-align: right
footer-left: "Engineering report"
footer-center: "Design office"
footer-right: "{page} / {pages}"
---

Design report

# Example project

<!-- pagebreak -->

# Contents

<!-- toc -->

<!-- pagebreak -->

# Scope
```

- **pdf-layout** accepts `standard` or `report`. The report layout prints headings in uppercase in the body colour, justifies paragraphs and places the logo to the right of the two header fields. The original heading text stays intact in Markdown. Styles named **Seletuskiri** or ending in **· Seletuskiri** default to this layout.
- Use `\n` inside double-quoted values for multiple lines. The variables `{page}` and `{pages}` print the current and total page numbers.
- **pdf-cover** styles the material before the first page break as a title page. The table of contents links to subsequent headings through level three. Put each directive on its own line with blank lines around it.
- Append `-align` to a header or footer field name and choose `left`, `center` or `right`. Use **My logos** in the PDF dialog to save and reuse logos on this computer. A reference such as `mardiq-logo:studio.png` needs the same saved logo on another computer. For portability use a relative file path.
- **header-logo** accepts a relative path such as `images/logo.png`. Keep images in the document folder or its subfolders. Remote images are represented by their addresses. A missing local asset stops export before the destination is replaced.
- **pdf-style** names a built-in or imported style. If it is unavailable, the dialog uses the current reading style. Import custom styles through **Reading styles** first.

The command `mardiq --export-pdf report.pdf report.md` exports without opening a window. It defaults to the document's light style unless the Markdown specifies an available style. The built-in [Typst](https://typst.app/) engine runs locally and uses embedded [DejaVu](assets/DejaVu-LICENSE.txt) and Libertinus fonts. It does not execute document text as template code.

## Updates

On Windows, Mardiq automatically looks for a newer release on GitHub a few seconds after it starts and every 12 hours while it runs, at most once in six hours across all windows. Select **Check for updates** next to the version number in the three-dot menu to check immediately and see the result. A newer **mardiq.exe** is downloaded in the background and checked against the release key built into the application; the status bar then says that it will be installed on close. When the last Mardiq window closes, the file is replaced where it is, for an installed copy and a portable one alike. Unsaved changes keep their normal close confirmation and nothing restarts by itself. Replacing the file needs write access to its folder; if that fails, the next launch says so once and that version is not tried again. Failed automatic checks are silent. Set **MARDIQ_UPDATE=off** to disable update checks.

To publish a release, set **version** in Cargo.toml, commit, then tag that commit **v<version>** and push the tag. The Windows workflow tests, builds the executable and the installer, signs both and creates the GitHub release with **latest.json**. The signing key is the repository secret **MARDIQ_SIGNING_KEY**; keep a backup outside the repository and never commit it. A signature names the version and file it was made for, so an older build cannot be offered as a newer one. **scripts/release-sign.mjs keygen** creates a new key pair; changing the key means releasing one more version signed with the old key that carries the new public key.

## SuperCommander

Use a SuperCommander build containing the Mardiq integration. Enable **Open Markdown in Mardiq (F3/F4)** in its settings. Install Mardiq or place the two executables side by side. F3 and F4 open Markdown from file panes and search results in a separate window. Closing it returns to SuperCommander.

Standalone invocation accepts **--view** or **--edit**, optional **--line N --column N**, then **--** and a file path. Pass **--edit** to start editing immediately. Positions start at one and columns count Unicode scalar values.

In host mode, SuperCommander starts one child with **--stdio** and supplies one UTF-8 JSON object per line in each direction. Mardiq requests **open** with version 1. The host replies with the document ID, title, text, revision and writing permission. **asset** requests a relative image path and returns base64 bytes. **save** sends text and its expected revision and receives the new revision or an error. The host owns local, UNC, SFTP and ZIP access. ZIP is read-only. Files beyond the host editor's 4 MiB limit use the existing SuperCommander viewer.

## Build and verification

On Linux x86-64, run `cargo build --locked --release`. To package both Linux downloads, install `squashfs-tools`, `binutils` and `dpkg`. Download and verify the [AppImage type 2 runtime](https://github.com/AppImage/type2-runtime/releases) for x86-64, then run `scripts/build-linux.sh /path/to/runtime-x86_64`. Attach `dist/Mardiq-x86_64.AppImage` and `dist/mardiq_amd64.deb` to the same GitHub release as the Windows files.

On Windows, run **cargo build --locked --release --target x86_64-pc-windows-msvc**. From WSL with the MSVC Rust target, cargo-xwin, LLVM and NSIS installed, run **scripts/build-windows.sh** to create both release artifacts. The Windows build statically links the Visual C++ runtime.

Run **cargo test --locked** for file fidelity, formatting, parser ranges, themes, media rendering and update verification. On Windows, **scripts/windows-smoke.ps1 -Executable PATH** checks the native editor with a temporary file. **scripts/windows-performance.ps1 -Executable PATH** measures start-to-captured-frame and input-to-captured-frame latency. Both use a private profile. Mardiq draws only when something changes, so an idle window uses no processor time.

Set **MARDIQ_CAPTURE** to a PNG path to save one settled frame and exit; this works on every platform and needs no screen capture tool. **MARDIQ_CAPTURE_STATE** takes a comma-separated list such as **source**, **read**, **gallery**, **specimen**, **focus**, **find=text** or **scroll=600** to choose what the frame shows. The SuperCommander checkout includes **scripts/windows-mardiq-smoke.mjs** for the paired Windows applications.

Reading styles, language and recovery drafts live in the per-user application data directory. Set **MARDIQ_DATA_DIR** to use an isolated profile.
