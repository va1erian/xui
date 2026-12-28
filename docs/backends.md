# Backends

A **backend** implements [`xui_core::backend::Backend`](architecture.md#the-backend-contract):
it owns the event loop, creates windows and nodes, decodes native input into
portable `Event`s, paints and measures text. The application chooses one and
hands it to `xui_core::run_app`.

| Backend | Crate | Window | Painting | Native handle | Modal |
|---|---|---|---|---|---|
| `WinitBackend` | `xui-canvas` | `winit` | `tiny-skia` → `softbuffer`, or GL | no | no |
| `OffscreenBackend` | `xui-canvas` | none | `tiny-skia` into an RGBA surface | no | no |
| `GlWidget` host | `xui-canvas` | `winit` | `glow`/OpenGL (whole client area) | no | no |
| `WebBackend` | `xui-canvas` | elements of a web page | `tiny-skia` → a canvas | no | no |
| `D2dBackend` | `xui-d2d` | one Win32 window | Direct2D and DirectWrite | yes (`HWND`) | yes |

Every backend runs the **same portable widgets**. This is the point of the
split: an app written against `xui-core` works on Windows, on Linux/macOS through
winit, and headlessly in tests. `WinitBackend` (the umbrella crate's `canvas`
feature, on by default) runs everywhere.

`WinitBackend`, the GL host and the OS clipboard live behind `xui-canvas`'s
default `winit-backend` feature. With `default-features = false` the crate
compiles over `xui-core`, `tiny-skia` and `cosmic-text` alone and exposes only
the software painter core (`SkiaCanvas`, `Surface`, `measure_text`,
`OffscreenBackend`) — the starting point for a custom backend on a target with
no windowing system.

## `WinitBackend` — portable, software-rendered

`crates/xui-canvas/src/backend/`. A `winit` event loop composites the widget
nodes into an RGBA buffer with `tiny-skia` and presents it through `softbuffer`.
It is the backend to use on Linux and macOS, and a useful reference renderer on
Windows.

```rust
use std::rc::Rc;
use xui_core::backend::Backend;
use xui_canvas::WinitBackend;

// Must be built on the process's main thread; the loop is consumed by run().
let backend: Rc<dyn Backend> = Rc::new(WinitBackend::new());
```

- Nodes are kept in creation order (later draws on top; `raise` moves a node
  last, with everything inside it). Input is hit-tested and translated into the node's own coordinates.
- DPI comes from the window's `scale_factor` (`round(scale × 96)`). The app is
  built only after the real window exists (`Backend::run_with`), so widgets lay
  out at that scale from the start; when the scale changes later the backend
  rescales node bounds to the backing pixels.
- Text is shaped with `cosmic-text`, which also gives hit-testing and selection
  geometry through the `TextShaper`/`TextLayout` seam.
- `capture` composites into an offscreen surface.
- A window icon (`Launch::icon`, `PlatformSpec::icon`) goes to `winit` as one
  image, the largest given, which the platform scales (on Windows it is set as
  the task bar icon too); a `WindowIcon::Resource` loads on Windows only, at
  the system's default size. Icons are not reloaded on a DPI change.
- No `native_window`, and no nested modal loop (`run_modal` reports
  `Unsupported`, so `Ui::open_modal` is unavailable on this backend).
  Non-modal secondary windows (`Ui::open_window`), multiple top-level windows
  and timers all work.
- Animation frames (`request_frame`) are scheduled next to the timers, at the
  refresh rate of the window's monitor. Like the timers, they do not run while
  the platform is inside a live resize, where `about_to_wait` does not run.
- **One event loop per process.** `WinitBackend::new` must run on the main
  thread; you cannot tear the loop down and build another in the same process.

## `OffscreenBackend` — headless snapshots and tests

`crates/xui-canvas/src/offscreen/`. A full software `Backend` with no OS window,
so it runs on any platform (including headless CI). It renders with the same
node/clip/cull logic as the windowed backend.

```rust
use std::rc::Rc;
use xui_canvas::OffscreenBackend;

let backend = Rc::new(OffscreenBackend::new());
// ... run_app(backend.clone(), spec, |ui| { ... }) ...
let image = backend.render(window).unwrap();      // RgbaImage
let bytes = image.pixel(x, y);
```

- `open_window_at(spec, dpi)` opens a window at an arbitrary DPI, for
  high-DPI layout tests; `Backend::open_window` uses 96.
- `inject(window, event)` delivers a synthetic event to the topmost node under
  its position, translating coordinates.
- `set_gl_content`/`clear_gl_content` mirror the windowed GL seam so a
  `GlWidget`'s software fallback can be tested. The offscreen backend never
  creates a GL context.
- `render(window)` returns an `RgbaImage { width, height, pixels }`;
  `present(window, |frame| ..)` lends the frame without copying it, with the
  rectangles repainted. Only what changed is repainted (see
  [Repainting only what changed](#repainting-only-what-changed)), and
  `invalidate_window` marks the whole window stale.

This is how the `xui-core` and `xui-canvas` unit tests render deterministic
snapshots without a desktop.

## `WebBackend` — in a web page

`crates/xui-canvas/src/web/`, on `wasm32-unknown-unknown` with the `web-backend`
feature, which the umbrella's `canvas` feature turns on there. It gives the
`OffscreenBackend`, which paints and routes events, the elements and the events of
the page:

- **The browser owns the loop.** `run` returns at once and the backend keeps the app
  (`Backend::keep_running`); every event, timer, wake and frame is a call from the
  browser. A frame is asked for only when something changed.
- **Pixels are the display's own.** A canvas has as many pixels as it covers of the
  display, on its pixel grid, and the window's DPI is `96 × devicePixelRatio`. Zooming
  the page or moving it to another display lays the app out again. Pointer positions
  keep their fraction of a CSS pixel. `scripts/test_web.py` compares the page with the
  canvas pixel by pixel at scales from 1 to 3.
- **Windows.** The first fills the page; others float over it with a caption, and can
  be moved, sized and closed. There is no modal loop.
- **A finger or a pen** is a mouse with one button: it taps, taps twice and drags. A drag
  over a list selects; it does not scroll it, for which there are the scroll bars.
- **The pointer lock** is held once the browser grants it, which takes a click. One that is
  refused is told as a lost one (`PointerLockLost`).
- **Text** goes through a hidden text field, for input methods. A page may read the
  clipboard only when the user pastes, so Ctrl+V arrives with the browser's `paste`
  event; a Paste command of a menu brings what was pasted or copied in the app last. What
  an input method is composing is not shown until it is done, and its list of candidates opens
  at the corner of the page.
- **`set_native_surface`** makes a `<canvas>` over the node, with a
  `raw-window-handle` web handle (`canvas[data-raw-handle="…"]`). It is shown where a
  native child window would be: not while a popup lies over the node.
- **Fonts** have to be registered with `add_font`; the first is the default, the first
  monospaced one is `"monospace"`.
- `Instant::now` of the standard library panics there; use `Ui`'s clock or `web-time`.

See `crates/xui/examples/web` for an app and how to build it.

## `D2dBackend` — Windows only, a fifth of the size

`crates/xui-d2d/`. One Win32 window per xui window; every widget is a painted
node of a scene xui keeps itself (as in `xui-canvas`), drawn with an
`ID2D1HwndRenderTarget` at 96 DPI and shaped with DirectWrite. Windows provides
the window, the message loop, input, the clipboard and the native file dialogs;
there is no `winit`, `tiny-skia` or `cosmic-text` in the tree, which is about
0.1 MB of backend code against about 2.4 MB (see
[the plan](plans/d2d-backend.md) for the numbers).

```rust
use std::rc::Rc;
use xui_d2d::D2dBackend;

xui_core::app("Hello")
    .backend(Rc::new(D2dBackend::new()))
    .run(|ui| { /* ... */ })
```

- `run_modal` is a nested message loop and `file_dialog` the Common Item Dialog.
- `native_window` returns the window's `HWND`, for an app's own OS integration.
- **Window icon:** with no icon set, every window shows the executable's first
  icon resource (the one Explorer shows), so an app that embeds one needs no
  code. A `WindowIcon` set by the app is loaded at the big and small icon sizes
  of the window's DPI (images are resampled), and reloaded on `WM_DPICHANGED`.
- Covered: DPI (per-monitor v2) and `DpiChanged`, mouse with capture, keyboard
  and Tab traversal, timers, `wake`, clipboard text, system dark mode and
  reduced motion, cursors, the whole `Canvas` trait, text shaping,
  [native surfaces](#native-surfaces) and the pointer lock.
- **Pointer lock** hides the cursor, pins it to the middle of the window and
  sends the node raw relative motion (`WM_INPUT`) as `Event::PointerDelta`.
  `Esc` (swallowed), focus loss and deactivation end it with
  `PointerLockLost`; node removal, window close and dropping the backend end it
  silently. Ending it removes the process's raw mouse registration.
- **Paint cost:** DirectWrite layouts (up to 2048) and per-window gradient stop
  collections (up to 64) are kept between draws and allocate nothing on a hit.
  Other per-draw allocations (gradient brushes, path geometries, rounded-clip
  layers) remain, and every `WM_PAINT` replans all nodes: the damage list of
  [the canvas backend](#repainting-only-what-changed) is not shared yet.
- **Frame pacing:** `request_frame` is served by a high-resolution waitable
  timer the message loop waits on next to the queue, set to the refresh period
  of the monitor the window is on (read at each request, so a dragged window
  follows its monitor). The render target keeps the default present, whose wait
  for vblank coalesces repaints driven by a 1000 Hz mouse (hover, drags) to the
  display rate. That wait is on the primary monitor's vblank, so with a slower
  primary a window on a faster monitor is capped at the primary's rate; pacing
  repaints ourselves, which would lift the cap, is future work. Where the timer
  cannot be created (before Windows 10 1803) `request_frame` returns `false`
  and the core falls back to a 16 ms timer. While Windows runs its own modal
  loop (dragging or sizing a window border, a native menu) no frame is
  delivered until it ends.
- Not covered: IME, UI Automation, borderless windows and Mica/Acrylic, drag
  regions, `capture`, `GlWidget`.

## Detached nodes

`Ui::set_detached(id, true)` shows a node, with everything inside it, in an OS
window of its own that floats over the node's window. The node stays in the
scene: its parent, state, events and bounds are as before, except that the
bounds may lie outside the window. `DockArea` uses it for `.detachable()`.

| | Canvas (winit) | Direct2D | Headless |
|---|---|---|---|
| Detached nodes | none (`set_detached` returns `false`) | yes | none |

winit could place such windows on Windows, macOS and X11, but not on Wayland,
where a client cannot position a top-level window; `WinitBackend` has none.

How `D2dBackend` does it (`backend/pane.rs`):

- A detached node gets a **pane**: a borderless window owned by the top-level
  one, so it stays above it, has no task bar button, and hides when the main
  window is minimized. It is never activated. The main window keeps the
  keyboard, so shortcuts and Tab work across both.
- A pane shows the scene in the main window's coordinates from another origin.
  The main window takes the mouse capture even for a press in a pane, so a drag
  goes on when its node is detached or put back under the pointer.
- When the main window moves, a pane stays where it is on the screen. Its node's
  bounds change instead, and the node gets `Event::Moved`. A pane left on no
  monitor comes back to the nearest.

Limits: a pane is drawn at the DPI of its main window on every monitor.
Drop-down lists and tooltips inside one stay inside it (`Ui::popup_area`), and a
`Menu` built for the window shows in the window, where a pane that lies over it
hides it. An in-window `Dialog` hides the panes that lie over it while it is
open; the others take no input, but are not dimmed.

## Native surfaces

`Ui::set_native_surface(id, true)` gives a node a native child window of its
own, which `Ui::native_surface(id)` hands out as a `NativeSurface` (window and
display handles, `Send + Sync`) once it exists, for a render thread to make a
swap chain on. Frames drawn there reach the screen without the software
composite, which a GL widget cannot avoid. Both windowed backends keep the child
on the node's bounds, show it only while the node is visible, lies wholly inside
its clips and has no popup over it (a window cannot be clipped as a painter is,
and a popup is drawn under it; the node's painter shows meanwhile), pass its
pointer input on as the node's, and show the node's cursor over it. Once the
node gives it up, is removed or its window closes, the surface refuses its
handles (`HandleError::Unavailable`); a swap chain made earlier works until the
window closes.

| | `WinitBackend` | `D2dBackend` | `OffscreenBackend` |
|---|---|---|---|
| Native surface | Win32 and X11 | Win32 | none (`native_surface` is `None`) |
| Made | on the event loop, after the window exists | at once | |
| Window is destroyed | when the last holder drops it | when the last holder drops it, or with its parent | |

A widget draws through its painter whenever `native_surface` is `None`, so the
same code runs everywhere. `crates/xui-canvas/examples/native_surface.rs` and
`crates/xui-d2d/examples/native_surface.rs` present a `softbuffer` gradient into
one.

## Repainting only what changed

`WinitBackend` and `OffscreenBackend` share one compositor
(`crates/xui-canvas/src/compositor.rs`) and one scene
(`crates/xui-canvas/src/scene.rs`), so a frame costs what changed, not the
size of the window. At 1080p, with a 400x300 card of about 30 widgets
(`cargo run --release -p xui-canvas --example damage_bench`, on a 20-thread
Intel Core Ultra 7 desktop, Windows 11), an idle frame costs 0 ms and a card
moved one pixel about 0.4 ms on the flat themes and about 2.6 ms on
Midnight (whose rounded, gradient faces cost more to paint), where every frame
used to composite the whole window, clone it and convert it: about 4 to 6 ms,
machine dependent. A forced repaint of the whole window is about 1.3 ms on the flat themes and 10 ms on Midnight.

**The scene.** Nodes are kept by id, with their paint order (a raise is cheap)
and their children, so a lookup, a destroy cascade and a frame's planning are
linear in the nodes they touch, not quadratic.

**Damage.** Each window keeps what changed since its last frame as a short list
of rectangles. A change to a node says which window pixels it can have changed:

- a **move** or **resize** marks the old and the new place of the node and of
  everything inside it; **show** and **hide** the place it had or has; a
  **destroy** the place of the whole subtree; a **clip** change what the
  descendants showed and show now; a **raise**, a **text** or **painter**
  change and `invalidate` the node's own place;
- `invalidate_rect(node, rect)` marks `rect`, in the node's coordinates,
  trimmed to what its ancestors' clips show;
- **an input event delivered to a node** marks the node's place after the
  delivery, whether or not the node reported it handled, so a widget that
  forgets to invalidate itself cannot leave its old pixels behind. A press, a
  release, a wheel step, a key, a character, a focus change, a capture change
  and the pointer leaving all mark it. "Handled" is not consulted: a host
  reports it only when the widget's mapper returned a message, and a widget
  that repaints in response to a key and returns none has consumed it all the
  same (a stale pixel is a correctness bug, extra damage a cost). A plain pointer
  move is not marked: hover changes arrive as the widget's own invalidate and
  as the `MouseLeave` of the node the pointer left, and marking every control
  the pointer crosses would repaint it for a pixel of movement. The cost, in a
  random input session over the 43 demos, is a mean damage of about 49.8k px
  per frame against 24.0k with no rule; at 1080p a repainted card of about 30
  widgets costs about 0.4 ms on a light theme and about 2.4 ms on Midnight
  (release, `damage_bench`);
- a window **resize**, a **DPI** or **theme** change and GL content marks the
  whole window, the fallback that is always correct.

**Reach.** A node's *reach* is its bounds, trimmed to its ancestors' clips and
grown by the **overdraw margin**: 8 design units, so 8 px at 96 DPI and 12 at
144 (painters draw rings and glows in design units). Painters draw a little
outside their bounds (a 1 px outline covers half a pixel beyond its edge; a
focus ring or the Midnight theme's accent glow reaches about 6 px), and the
margin keeps a neighbour's overdraw in a repainted area and a moved node's
overdraw from being left behind.

**A painter cannot draw outside its reach.** The compositor clips each painter
to it, in a frame of damage and in a frame of the whole window alike, so a
repaint of damage equals a repaint of everything for any painter. A widget that
has to draw further out than the margin (a shadow, a long label) has to give
its node bounds that cover it. `invalidate_rect` marks part of a node; it does
not extend what the node may draw. Damage rectangles are grown by the same
margin, a damaged rectangle repaints every node whose reach touches it, and
the list holds at most eight rectangles: a rectangle inside one is dropped, two
merge when their union is no bigger than the two together, and past the bound
the closest pair merges. Many small damages therefore become a few rectangles,
and a frame repaints each once.

**Repainting a rectangle** (`Surface::paint_region`) runs the painters over a
scratch pixmap as large as the surface, in the surface's own coordinates, with
the rectangle's pixels copied in first and only those copied back, so what it
leaves is bit-for-bit what a whole-window repaint draws there: curved and
slanted edges, gradients and clips come out the same. Rectangle fills, text and
unscaled images are trimmed to the rectangle as they are drawn, and a clip mask
is built over the rectangle its outline reaches, which keeps the cost near the
rectangle's area. The differential tests assert equality after every step of
seeded random sequences of node operations and of scripted sessions of the real
widgets (see [Development](development.md#property-tests)).

**Input.** `OffscreenBackend::inject` delivers what the windowed backend
delivers: a move onto another node tells the node it left (`MouseLeave`), a
press moves the keyboard focus to the node it lands on (`KillFocus` to the old
holder, `SetFocus` to the new one) before the node sees the press, and
`Backend::focus` tells both holders, and `Backend::focus_holder` names the new
one from inside that `KillFocus` (a menu uses it to tell the focus moving to its
bar or another level from the user clicking away). A press where no node can
take the focus (bare window, a drag region, the resize frame) takes it from a
popup surface that holds it and from no other holder, so a menu or a combo box's
list closes on a click outside it while an edit keeps typing. The windowed
backends do the same when the window loses the focus, and `D2dBackend` on a press
on the title bar or a border. A session driven headlessly
therefore shows the focus rings, carets and hover states of a real one.

The pointer leaving the window sends `MouseLeave` to the node under it, unless a
node holds the capture: a drag goes on outside the window, and the canvas
backends send it on the release that ends the drag there. The window gaining or
losing the activation sends `Event::Activate` to the window (`WidgetId::NONE`)
and then to its focused node, after a popup that held the focus was dismissed.
The node keeps the focus and gets no `KillFocus`, but the keys held at that
moment may be released unseen, so a widget that follows a held key (a modifier,
say) forgets it on `Activate { active: false, .. }`, and invalidates itself if it then
looks different. Inject either event to drive it headlessly.

**Presenting.** A window keeps its frame between frames, and a frame with no
damage paints nothing and allocates nothing. The windowed backend hands
`softbuffer` only the repainted rectangles (`present_with_damage`) when the
buffer still holds the previous frame (`Buffer::age() == 1`) and the window can
be patched; otherwise (an unknown or older buffer, a resize, a window shown
again after `Occluded`, a frame that could not be handed over) it converts and
presents the whole frame, which costs a conversion and not a repaint because
the persistent frame holds every pixel. A redraw that arrives with nothing
repainted (an expose) presents the whole buffer. On X11, where a server without
a compositing manager clears an exposed area and winit reports the expose as an
ordinary redraw that cannot be told from our own, only the rows that changed
are converted and the whole buffer is presented. A window with GL content
repaints whole every frame, since the GL frame changes behind the compositor's
back. `OffscreenBackend::present(window, |frame| ..)` lends the frame and the
rectangles repainted without a copy; `render` is `present` plus a copy;
`invalidate_window` marks everything stale, for a test that changed what a
painter draws behind the backend's back.

> The windowed present path is **compile-checked on Windows, Linux and macOS
> and reviewed, not run**: it needs an event loop and a display. `softbuffer`'s
> buffer age is read as documented (1 on Win32 and X11 after the first present
> of a size, 0 on macOS, tracked on Wayland); that is the part to watch on a
> new platform.

## GPU rendering on the canvas backend

A `WinitBackend` window can host a GPU renderer. Install a `GlWidget` and the
backend renders `glow` OpenGL frames through a `GlSurface` (a `glutin`
core-profile 3.3 context on the winit window) into a texture, reads them back and
composites them through the software painter model, so GL content is one painter
among many — the whole client area with `set_gl_content`, or one pane with
`set_gl_content_on`:

```rust
use xui_canvas::{GlWidget, glow};
use xui_canvas::glow::HasContext;

impl GlWidget for Visualizer {
    // Software fallback: runs when no GL context can be created.
    fn paint(&self, canvas: &mut dyn xui_core::backend::Canvas, bounds: Rect, theme: &Theme) { /* ... */ }

    fn paint_gl(&self, gl: &glow::Context, bounds: Rect, theme: &Theme) { /* issue GL calls */ }

    fn gl_teardown(&self, gl: &glow::Context) { /* free GPU resources while current */ }
}

// From inside run_app's `make`, with an Rc<WinitBackend> in hand:
backend.set_gl_content(ui.window(), Triangle::new());

// Or fill one node's pane, laid out like any other widget:
backend.set_gl_content_on(visualizer_node, Triangle::new());
```

```text
cargo run -p xui-canvas --example gl
```

Constraints worth knowing:

- **Composited, not a takeover.** A GL frame is rendered into an offscreen
  texture, read back as pixels and composited through the same software surface
  as CPU nodes: window-level content is the base layer and node-level content
  sits at its node's bounds, so a GL visualizer can share a window with ordinary
  widgets.
- **Fallback is permanent.** If no display/config/context can be created, or a
  frame cannot be rendered, the backend switches to the software `paint` path
  for good, so the window stays usable. `gl_teardown` runs with the context
  still current.
- The crate's `unsafe` lives under `src/sys/`: the GL context and `glow`
  loader (`sys/gl/`), the child windows behind native surfaces, and the
  system's double-click and animation settings. Every other module forbids
  it.
- `glow` is re-exported as `xui_canvas::glow` so an implementor names the exact
  version the crate loads.

## `xui-blitz` — a web view

`crates/xui-blitz` is the web view. Its pages are parsed, styled, laid out and painted by
[Blitz](https://github.com/DioxusLabs/blitz) (html5ever, Stylo, Taffy,
Parley), pinned from crates.io, on an engine thread per view; the visible part
is rasterised with `vello_cpu` and drawn with `Canvas::draw_image`, so
`BlitzView<M>` is a custom-painted node on any backend. Blitz draws its own
glyphs from font files (system fonts, or `xui_blitz::register_font` where there
are none), so text does not go through `Ui::text_shaper`.

One builder covers both uses: `follow_links(false)` (the default) reports links
and form submissions as `BlitzViewEvent::LinkClicked`, as a mail or help reader
wants; `follow_links(true)` opens them, as a browser does, through the
application's `Fetcher` for `http(s):`, with downloads offered to its
`Downloader`. Selection, Ctrl+C (`CopyRequested`), form fields, overlay
scrollbars and the theme's light/dark (`prefers-color-scheme`) are Blitz's own.
`scripts/engine-compare/` renders fixtures with Blitz and with headless Chrome,
and measures what Blitz adds to a binary.

## File dialogs and the filesystem seam

`FileDialog` is the portable open/save picker. Before it draws, `open()` asks
the backend through `Backend::file_dialog(window, &FileDialogRequest)` with plain
xui values (mode, title, initial directory, suggested name, extension filters,
whether the result must exist):

- The default returns `FileDialogOutcome::Declined`, so the portable modal runs.
- `Chosen(PathBuf)` / `Cancelled` skip the modal and call the app's
  `on_accept`/`on_cancel` directly, so the application never knows which picker
  answered.

`WinitBackend` does not implement the hook; a canvas build on a desktop could
add a portal later.

The portable card reads directories through `widget::FileSystem`:

- `list(dir) -> io::Result<Vec<Entry>>`, `is_dir`, `exists`, `home() ->
  Option<PathBuf>` and `roots() -> Vec<PathBuf>` (possibly empty).
- `StdFileSystem` (the default) uses only `std::fs`/`std::env`.
- Every call may fail — an unreadable directory, a missing home, no roots — and
  the dialog shows the error inline, keeps the previous listing and never
  panics. It does not require symlink resolution, permissions, timestamps or
  sizes.

A new backend or OS therefore only has to provide the standard library's
filesystem calls (`std::fs::read_dir`/`metadata`) **or** its own `FileSystem`
impl passed to `FileDialog::file_system` — nothing else: no native picker, no
portal, no new dependency. LazyOS, while its Linux syscalls are incomplete, is
the motivating case for the second option.

## Combining backends

**Compile-time selection with the umbrella.** Depend on `xui`; its `canvas`
feature is the default:

```toml
[dependencies]
xui = "0.1"
```

The umbrella's bare names are the portable widgets (`xui::Label`,
`xui::run_app`, … are `xui_core`'s); `xui::xui_canvas` re-exports the backend
itself.

**Things you cannot mix.** A window belongs to exactly one backend: its nodes,
painters and event sink all live there, and a `WidgetId` is meaningless to
another backend. The offscreen backend is a separate world used for rendering,
not a window you show. GL content is the exception inside a canvas window, but it
is composited like any other node and can cover the whole window or one pane.

**Choosing.** Use `WinitBackend` (the default): it runs everywhere. On
Windows, `D2dBackend` (`xui-d2d`, depended on directly: the umbrella has no
feature for it) is a much smaller alternative drawn with Direct2D, with modal
windows and the Common Item Dialog. Use `OffscreenBackend` in tests and build
tooling. [Getting started](getting-started.md) walks through the decision.
