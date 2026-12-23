# Mardiq

Mardiq is a native Rust Markdown reader and editor for Windows 11 x64. Open a Markdown file, edit its formatted text, or switch to source. The five reading styles, visual theme editor, equation renderer and Mermaid renderer work offline. The interface supports Estonian and English.

You can also open Markdown files from [SuperCommander](https://github.com/rihokirss/SuperCommander), a dual-pane file manager for Windows. [Set up the integration](#supercommander) to read with F3 and edit with F4.

**[Download for Windows x64](https://github.com/rihokirss/Mardiq/releases/latest/download/Mardiq-setup-x64.exe)** · [Portable executable](https://github.com/rihokirss/Mardiq/releases/latest/download/mardiq.exe) · [Release notes](https://github.com/rihokirss/Mardiq/releases/latest)

## Screenshots

![Mardiq editing the handbook with the document outline, formatting ribbon, tip and keyboard shortcut table](docs/screenshots/document.png)

| Reading in dark mode | Searching Markdown source | Choosing a reading style |
| --- | --- | --- |
| [![Rust code, a Mermaid flowchart and an equation](docs/screenshots/reading.png)](docs/screenshots/reading.png) | [![Markdown source with a highlighted search result](docs/screenshots/source.png)](docs/screenshots/source.png) | [![The five reading styles alongside the handbook](docs/screenshots/styles.png)](docs/screenshots/styles.png) |

## Run

Run **mardiq.exe** directly or use **Mardiq-setup-x64.exe** to register `.md` and `.markdown` files. The finish page offers to open Mardiq in Windows Default apps if either file type still needs to be assigned to Mardiq. Starting without a file opens an editable handbook. Drop a Markdown file on the window to open it. The window reopens at the size and position where it was closed, and each file reopens at the place where it was last read. The three-dot menu contains New document, recent files, Save a copy and language.

One bar holds the document name, the Document/Source switch, Save, reading view, find, focus and reading styles. Existing files open in reading view, which hides the formatting ribbon and ignores typing. Select **Edit** or press F4 to edit. Find is case-insensitive, marks every match in both views and steps through them with Enter and Shift+Enter.

Use the **−** and **+** buttons in the status bar or hold Ctrl while scrolling to zoom. Click the percentage to reset to 100%. Mardiq remembers your zoom level. The appearance switch offers System, Light and Dark. Each mode remembers its own reading style. The window title bar, menus, dialogs, code colours, diagrams and the document follow the active palette.

The formatting ribbon provides paragraph and H1–H6 previews, bold, italic, strikethrough, inline code, links, lists, quotations, tables, images, footnotes, callouts, equations and Mermaid diagrams. Click a formula or diagram to edit its source beside the preview. In Reading styles, duplicate a preset to customize it, or import/export a versioned theme file.

| Shortcut | Action |
| --- | --- |
| Ctrl+O / Ctrl+N | Open / new document |
| Ctrl+S / Ctrl+Shift+S | Save / save a copy |
| Ctrl+Shift+M | Switch between document and source |
| Ctrl+B / Ctrl+I / Ctrl+K | Bold / italic / link |
| Ctrl+Alt+0 through 6 | Paragraph or heading level |
| Ctrl+E | Switch between reading and editing |
| Ctrl+plus / Ctrl+minus / Ctrl+0 | Zoom in / out / reset |
| Ctrl+F | Find in the document |
| Enter / Shift+Enter, F3 / Shift+F3 | Next / previous match |
| Backspace at the start of a paragraph | Join it to the paragraph above |
| Ctrl+Z / Ctrl+Y | Undo / redo in either view |
| F11 / F10 | Focus mode / close |
| F4 | Edit a writable document opened for viewing |

## Updates

Mardiq automatically looks for a newer release on GitHub a few seconds after it starts and every 12 hours while it runs, at most once in six hours across all windows. Select **Check for updates** next to the version number in the three-dot menu to check immediately and see the result. A newer **mardiq.exe** is downloaded in the background and checked against the release key built into the application; the status bar then says that it will be installed on close. When the last Mardiq window closes, the file is replaced where it is, for an installed copy and a portable one alike. Unsaved changes keep their normal close confirmation and nothing restarts by itself. Replacing the file needs write access to its folder; if that fails, the next launch says so once and that version is not tried again. Failed automatic checks are silent. Set **MARDIQ_UPDATE=off** to disable update checks.

To publish a release, set **version** in Cargo.toml, commit, then tag that commit **v<version>** and push the tag. The Windows workflow tests, builds the executable and the installer, signs both and creates the GitHub release with **latest.json**. The signing key is the repository secret **MARDIQ_SIGNING_KEY**; keep a backup outside the repository and never commit it. A signature names the version and file it was made for, so an older build cannot be offered as a newer one. **scripts/release-sign.mjs keygen** creates a new key pair; changing the key means releasing one more version signed with the old key that carries the new public key.

## SuperCommander

Use a SuperCommander build containing the Mardiq integration. Enable **Open Markdown in Mardiq (F3/F4)** in its settings. Install Mardiq or place the two executables side by side. F3 and F4 open Markdown from file panes and search results in a separate window. Closing it returns to SuperCommander.

Standalone invocation accepts **--view** or **--edit**, optional **--line N --column N**, then **--** and a file path. Pass **--edit** to start editing immediately. Positions start at one and columns count Unicode scalar values.

In host mode, SuperCommander starts one child with **--stdio** and supplies one UTF-8 JSON object per line in each direction. Mardiq requests **open** with version 1. The host replies with the document ID, title, text, revision and writing permission. **asset** requests a relative image path and returns base64 bytes. **save** sends text and its expected revision and receives the new revision or an error. The host owns local, UNC, SFTP and ZIP access. ZIP is read-only. Files beyond the host editor's 4 MiB limit use the existing SuperCommander viewer.

## Build and verification

On Windows, run **cargo build --locked --release --target x86_64-pc-windows-msvc**. From WSL with the MSVC Rust target, cargo-xwin, LLVM and NSIS installed, run **scripts/build-windows.sh** to create both release artifacts. The Windows build statically links the Visual C++ runtime.

Run **cargo test --locked** for file fidelity, formatting, parser ranges, themes, media rendering and update verification. On Windows, **scripts/windows-smoke.ps1 -Executable PATH** checks the native editor with a temporary file. **scripts/windows-performance.ps1 -Executable PATH** measures start-to-captured-frame and input-to-captured-frame latency. Both use a private profile. Mardiq draws only when something changes, so an idle window uses no processor time.

Set **MARDIQ_CAPTURE** to a PNG path to save one settled frame and exit; this works on every platform and needs no screen capture tool. **MARDIQ_CAPTURE_STATE** takes a comma-separated list such as **source**, **read**, **gallery**, **specimen**, **focus**, **find=text** or **scroll=600** to choose what the frame shows. The SuperCommander checkout includes **scripts/windows-mardiq-smoke.mjs** for the paired Windows applications.

Reading styles, language and recovery drafts live in the per-user application data directory. Set **MARDIQ_DATA_DIR** to use an isolated profile.
