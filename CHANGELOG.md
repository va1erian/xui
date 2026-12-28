# Changelog

## Unreleased

### Added

- **xui in a web page.** On `wasm32-unknown-unknown` the umbrella's `canvas`
  feature runs an app on `WebBackend` (`xui-canvas`, feature `web-backend`): the
  same software-painted widgets on a canvas that fills the page, at the display's
  own pixels at any scale, with further windows floating over it, text from input
  methods, the clipboard, timers, animations, cursors, the pointer lock and a
  canvas of its own for a node (`Ui::set_native_surface`). Register the fonts with
  `xui_canvas::add_font` first. See `examples/web` and
  [Backends](docs/backends.md).
- **`Backend::keep_running`.** A backend whose event loop is not its own keeps the
  app after `run` returned. The default changes nothing.
- **The focused widget hears the window's activation.** `Event::Activate` goes
  to the window and then to the node with the keyboard focus, which keeps it, so
  a widget that follows a held key can forget it: its release may go to
  another window. It used to go to the window only, and only on `D2dBackend`;
  the canvas backends send it now too, and `OffscreenBackend::inject` delivers
  it the same way.
- **Code editor gutter clicks.** `Editor::on_gutter_click` reports a left press
  on the line-number gutter as a zero-based line, for example to toggle a
  breakpoint. With it set, such a press focuses the editor without moving the
  caret or selection, a double click reports twice and the corner beside the
  horizontal scrollbar does nothing; without it, nothing changes. The notepad
  example toggles breakpoint markers with it.
- **Code editor symbol clicks.** `Editor::on_symbol_ctrl_click` and
  `Editor::on_symbol_right_click` report a click on an identifier as a `Symbol`
  (its text, char range, line and column), the right click with the pointer too,
  for example to go to a definition or open a context menu. A reported press
  focuses the editor without moving the caret or selection; without a mapper,
  nothing changes. With a Ctrl+click mapper, the symbol under the pointer is
  underlined (`EditorTheme::link`) while Ctrl is held, until the pointer leaves
  or the window is deactivated while the editor has the focus. The notepad
  example uses both.
- **The canvas backend reports the Ctrl key.** Pressing or releasing it alone
  now raises `KeyDown`/`KeyUp` with `Key::CONTROL`, as Direct2D does.
- **Dockable panels.** `dock_area(center)` with `dock_panel(key, title,
  content)` is a `DockArea`: panels docked at any side of some content or
  floating over it, which the user drags, docks, floats, resizes and closes.
  `DockSide`, `DockLength`, `DockPanelState` and `DockState` describe the
  arrangement; `state()` and `restore` keep it, `reset` goes back to the first
  one. A floating panel stays inside the area unless the area is detachable,
  and panels are not tabbed. See `examples/controls/dockarea.rs`.
- **Panels that leave the window.** With `dock_area(..).detachable()` (or
  `DockArea::set_detachable`) a floating panel is a desktop window of its own,
  which the user drags out of the main window and back in to dock it. Direct2D
  only so far; elsewhere panels float inside the area. See the `d2d_palettes`
  example. Underneath are `Backend::set_detached` and `is_detached` (both
  defaulted), `Ui::set_detached`, `Ui::is_detached`, `Ui::popup_area`,
  `Event::Moved` and `NodeSpec::modal`, which marks a dialog's scrim.
- **`Backend::open_modal_window`** (defaulted to `open_window`) and
  **`WidgetHost::system_theme_changed`** (defaulted to nothing), for a backend
  that can own one window by another or watch the system's theme.
- **`Backend::parent`** (defaulted to `None`), **`Ui::window_bounds`** and
  **`ParentRef::widget`**, to find where a nested node is.
- **Apps inside a widget.** `Ui::embed` runs an `App` with its own message type
  in a widget of another app's window, so an app can live in a window of its own
  or in a page of `Tabs`. The `Embedded` it returns sends it messages, reports
  its title and its closing, and drops it. See the `embed` example.
- **Tabs can be pulled out.** `Tabs::on_pull` (and `tabs().on_pull(..)`) reports
  a tab dragged out of the strip.
- **Tabs report middle clicks.** `Tabs::on_middle_click` (and
  `tabs().on_middle_click(..)`) reports the tab clicked, for an app that closes
  its page.
- **An animation driver.** `motion::Animated` is a value that eases to its
  latest target and can be turned round mid-flight; `Ui::animate` (and
  `animate_with`, which also runs a closure per frame) starts one and repaints
  its node on every frame until it lands. A painter reads it with
  `Ui::frame_time`. `Motion::QUICK`, `REVEAL`, `TRAVEL` and `EXIT` are the
  motion tokens. A change is instant under the system's reduced-motion
  setting, after `Ui::set_animations(false)`, in design mode and on a backend
  with no clock, which is the headless default, so existing snapshots are
  unchanged. See `docs/motion.md`.
- **Frames at the display's refresh rate.** `Backend::now` and
  `Backend::request_frame` (both defaulted) and `Event::Frame` let a backend
  pace animation frames to the monitor a window is on. `WinitBackend` and
  `D2dBackend` implement them; `D2dBackend` ticks frames from a
  high-resolution timer in its message loop rather than `SetTimer`, which
  cannot tick faster than about 64 times a second. A backend that implements
  neither is ticked with a 16 ms timer. The headless backends gain `set_now`,
  `advance` and `frame_requests` for tests, and `OffscreenBackend::inject`
  now delivers window-level events (`Frame`, `Wake`, `Timer`, `Close`, ...)
  to the window even while a node has the focus.
- **`NodeSpec::steady`.** A node whose picture does not depend on input opts
  out of the repaint the backends make after delivering a press, a key, a
  focus change or the pointer leaving. The scrims of `Dialog`, `TaskDialog`
  and `FileDialog` are steady: moving the pointer from the scrim onto one of
  the dialog's buttons used to repaint the whole window under the translucent
  layer, which in a debug build delayed the button's hover by a second or more.
- **Button hover fades.** A `Button`'s hover colour eases in and out under the
  pointer. `Motion::QUICK` is now 180 ms on a cubic curve, so the hover, the
  click flash and the check box and toggle button changes are visible.
- **The `widgets` example runs on Direct2D** with `XUI_BACKEND=d2d` (Windows).
- **Animated tabs.** Selecting a tab (a click or `Tabs::select`) slides the
  accent underline to the new tab and scrolls the new page in from the side
  its tab is on, while the old page scrolls out. The selection and its
  message change at once. During the scroll both pages are hit-tested where
  they are drawn.
- **`TreeView` expands and collapses with a short animation.** The rows of the
  node are revealed in a band under it while the rows below slide with its
  edge, and the chevron turns. The model, hit-testing and scrollbar change at
  once; with animations off the tree paints as before.
- **Animated check box.** Toggling a `CheckBox` draws the check mark in (or
  out) over `Motion::QUICK`; the state and the message are unchanged and
  immediate, and without animations it paints as before.
- **Animated toggle button.** A `ToggleButton`'s face and label colours ease
  between unchecked and checked over `Motion::QUICK`, for a click, a key and
  `set_checked` alike (which still raises no event).
- **Animated progress bar.** `ProgressBar::set_value` eases the painted fill to
  the new fraction over `Motion::TRAVEL`; `value()` reports the new value at once.
- **Animated number field.** A stepper click or Up/Down key rolls the old text
  out and the new text in, vertically and clipped, over `Motion::REVEAL`.
  Typing, `set_value` and a step clamped at the range's end do not roll.
- **Menu popups unroll.** A menu opening from closed grows from its top edge in
  140 ms and rolls shut in 80 ms; the picked item's message is raised at once.
  Moving along the bar swaps the popup instantly. While it grows or shrinks
  the popup is hit-tested at the size it is drawn. No change with animations
  off or without a clock.
- **ComboBox list unrolls.** The drop-down list opens and closes like a menu
  popup, through the same helper, and takes no input while it rolls shut.
- **Sized status bar parts.** `StatusBar::set_widths` (and `.widths(..)` on the
  builder) takes a `PartWidth` per part: `Fill(n)` shares the room left over
  (the default, `Fill(1)`, is today's equal split), `Fixed(Dip)` and `Auto`
  (the text plus padding).
- **Checkable toolbar items.** `Toolbar::toggle_item` and `toggle_item_with_text`
  (and the same on the `toolbar()` builder, plus `checked(index, bool)`) add
  items a click latches, painted from the theme's `selection` and `accent`
  tokens. `Toolbar::is_checked` and `set_checked` read and set the state from
  `update` (a radio group is `set_checked` on the others), and
  `Toolbar::accessibility` reports each item's checked state.
- **Three more Lucide icons.** `Lucide::Camera`, `Eraser` and `Pipette`, vendored
  from the same `lucide-static` 1.48.0 release as the rest.
- **Nine more Lucide icons.** `Lucide::Brush`, `DoorOpen`, `Ghost`, `Grid3x3`,
  `Layers`, `Mountain`, `PaintBucket`, `ZoomIn` and `ZoomOut`, vendored from the
  same `lucide-static` 1.48.0 release as the rest and regenerated with
  `generate.py`.
- **Nearest-neighbour image scaling.** `Canvas::draw_image_sampled(image, rect,
  ImageSampling::Nearest)` magnifies pixel art with hard edges instead of
  blending; `ImageSampling::Smooth` is what `draw_image` does. A `Canvas` that
  does not override the method falls back to `draw_image`; the xui-canvas and
  xui-d2d canvases both do.
- **Every widget's `Properties` report `visible` and `enabled`.** A form
  designer (LazyRAD) can now show, hide, enable and disable any widget through
  `property`/`set_property`. `visible` is on every widget with a node and
  `enabled` on every one with a `set_enabled`; each is the widget's own
  setting, not one inherited from a container. `Ui::is_enabled(id)` reads the
  state `Ui::set_enabled` set.
- **`xui-markdown`, a read-only Markdown view.** `MarkdownView` shows CommonMark
  with GFM tables, strike-through and task lists, scrolled with the wheel, the
  keyboard and its own bar, with links reported through `on_link` (a `#slug`
  link to a heading scrolls there). Blocks on screen are laid out first and the
  rest on a timer that stops once all are done; text is shaped through the
  backend `TextShaper` and cached, and drawing a laid-out block shapes and
  allocates nothing (a paint lays out only blocks just coming into view).
  Opt-in: `xui`'s `markdown` feature re-exports it as `xui::xui_markdown`.
  Examples: `snapshot` (headless, light and dark) and `viewer` (a window).
- **`xui-markdown` selects, copies and highlights code.**
  - Selection: drag (scrolling past the edges), Shift+click, a double-click
    for a word, a triple-click for a block, and Ctrl+A.
  - Copy: Ctrl+C or `copy()` puts plain text on the clipboard, with list
    markers kept, code verbatim and tables as tab-separated rows.
  - `on_context` maps a right-click for the app's context menu.
  - Code: a `Highlighter` the app supplies colours code blocks line by line,
    in a `CodePalette` or the theme's tokens.
- **`xui-markdown` wraps long code lines and reports a document's first
  paint.** A code line wider than its block continues on more rows, ending
  after a space when one is in the row's second half; selection, copy and
  highlighting follow the rows (`MarkdownStyle::wrap_code`, on by default;
  off clips as before; a line over 4096 bytes is clipped). `on_painted` maps
  the first paint with room for text of each document shown to a message, for
  an app that reports when a page is on screen. `MarkdownStyle` gains a public
  field, so a struct literal needs `..MarkdownStyle::default()`.
- **`xui-markdown` draws images.** `on_image` reports each image's source as
  written (once per document, as its block is laid out, visible blocks first);
  the app reads and decodes it and hands it over with `set_image`. The view
  loads nothing itself. An image stands on the baseline at one pixel per
  design unit, scaled down to fit its line; it is clickable inside a link,
  selects as one character and copies as its alt text, which it shows until
  its pixels arrive. `Document::images` lists the sources and titles, and
  `Span::image` ties alt text to its image (a new public field, so a `Span`
  struct literal needs it).
- **`xui-d2d` gives nodes native child windows.** `Ui::set_native_surface` /
  `native_surface` work on the Direct2D backend as on `xui-canvas`: a Win32
  child window of the node's window, kept on its bounds, shown only while the
  node is visible, wholly inside its clips and with no popup over it, passing
  its pointer input and cursor on as the node's, and refusing its handles once
  given up. A GPU API presents into it without the Direct2D composite. The
  window's parent now clips its children (`WS_CLIPCHILDREN`).
- **`xui-d2d` implements the pointer lock.** `set_pointer_lock` hides the
  cursor, pins it, and sends the node raw relative motion as
  `Event::PointerDelta` (from `WM_INPUT`, unscaled and unclamped); the node
  takes the buttons and the wheel. `Esc` (swallowed), focus loss and
  deactivation end it with `PointerLockLost`; node removal, window close and
  dropping the backend end it silently. Ending it removes the process's raw
  mouse registration.
- **`xui-d2d` reuses shaped text and gradient stops.** DirectWrite layouts
  (up to 2048) and per-window gradient stop collections (up to 64) are kept
  between draws, so a repainted label or gradient allocates nothing on a hit.

- `TreeView::refresh_rows` replaces flat rows with a fresh read of the same
  tree and keeps the scroll position (clamped to the new rows), where
  `set_rows` goes back to the top. For a tree whose labels or expansion
  change while the user is scrolled down, as `ListView::refresh_model` is for
  a list.

- **Window icons.** `app(..).icon(..)` (on `xui` and `xui_core`) takes an
  `Image` or a `WindowIcon`: one picture at several sizes, or a Windows icon
  resource by id. Windows the app opens later (`open_window`, `open_modal`)
  inherit it unless their `PlatformSpec::icon` sets one, and
  `Ui::set_window_icon` changes it at run time. On `D2dBackend` a window with
  no icon set shows the executable's first icon resource, with no app code;
  icons load at the big and small sizes of the window's DPI and reload on a
  DPI change. `WinitBackend` gives `winit` the largest image, and on Windows
  sets the task bar icon too.
- **`D2dBackend::native_window`** returns the window's `HWND`, so
  `Ui::native_window()` works on the Direct2D backend.
- **`IconView` multi-selection gestures.** In multi-select mode a press on
  empty space and a drag draws a rubber band that selects the tiles it
  touches, live; Ctrl at the press toggles them against the selection, and
  the view auto-scrolls while the pointer is above or below it. Ctrl+A (and
  the new `IconView::select_all`, which raises no message) selects every
  item. A plain press on a tile of a multi-selection keeps the selection and
  collapses it only when the button comes up without a drag, so the whole set
  can be dragged; `ListView` does the same and gains `ListView::select_all`.

### Changed

- **Popups cast a shadow.** Menus, combo box lists and tooltips draw a drop
  shadow from `Theme::shadow`, stronger on a dark theme.
- **Windows follow the system's light or dark setting live**, on `D2dBackend`
  and in `xui-canvas` windows, until the app calls `Ui::set_theme`. They used to
  read it only when they opened. Windows opened later inherit the choice.
- **Examples renamed** so that none share an output file: `markdown_snapshot`,
  `rich_text_snapshot`, `d2d_cookbook` and `d2d_native_surface`.
- **`raise` takes the node's whole subtree along** on `xui-canvas` and
  `xui-d2d`: the node and everything inside it go above every other node of
  the window, keeping their order. A backend of your own should do the same.
- **`IconView` raises its selection message only when it changes**: the set
  for `on_selection`, the set or the focused item for `on_select`. Clicking
  the tile that is already the selection, or empty space with nothing
  selected, no longer raises one. Ctrl+click on empty space in multi-select
  mode keeps the selection instead of clearing it.

### Fixed

- **A status line that counts no longer repaints every tab strip.** A changed
  text lays the window out again, and `Tabs` repainted its strip and `Split` its
  divider on every such pass. They do so only when they moved or show something
  else now.
- **Enlarged images in a partly repainted window.** `SkiaCanvas` rasterised the
  whole of a scaled image for any repaint that touched its node; it now stops at
  the repainted part, as it did for unscaled ones.
- **`OffscreenBackend` keeps the keyboard focus of each window**, as the windowed
  backends do. Focusing a node in a second window took it from the first.
- **`"monospace"` with registered fonts.** With fonts from `add_font` the generic
  name gives the first monospaced one, not the first of all.
- **A hover ends when the pointer leaves the window** on `WinitBackend`: the
  node under it gets `MouseLeave`, as on `D2dBackend`. During a capture it waits
  for the release, so a drag still survives leaving the window. A `MouseLeave`
  passed to `OffscreenBackend::inject` means the same; it went to the focused
  node before.
- **Code editor clicks after a stale scroll offset.** After a smaller font or a
  shorter text left the view scrolled past the end (`set_options`,
  `insert_text`), the painter and the mouse disagreed about the first visible
  line, so a click landed lines away from the one under the pointer. Both now
  show the last full page, rather than the painter leaving blank space below
  the text, and the first wheel notch moves from there.
- **A combo box's list closes on a press outside it.** The open list is now a
  popup that holds the keyboard focus, so a press on another widget or on bare
  window closes it; it used to stay open. It also hides a native surface it
  lies over, and disabling the box closes it. While it is open
  `Ui::focus_holder` names the list, not the box: an `on_select` handler that
  checks the holder to recognise arrowing should also check the new
  `ComboBox::is_open` (a row click closes the list before it raises).
- **Menus and combo lists close when their window loses the focus**, and on
  `D2dBackend` on a press on the title bar or a border.
- **One row of a combo box's list is highlighted**, the one under the pointer or
  else the selected one, not both.
- **A combo box's list stays inside the window.** A list too long for the space
  below opens on the side with more room and scrolls with the wheel and the
  arrow keys. It shows at least one row, even where none fits. A box without
  items no longer opens.
- **The keyboard focus returns after a menu.** A command, `Esc` or `Menu::close`
  gives it back to the widget that had it, before the message is raised; it used
  to stay on the hidden menu. So does a dismissal that moves the focus nowhere:
  a press on bare window, or the window losing the activation.
- **A modal window is owned by its opener** on `D2dBackend`: it stays above it,
  has no task bar or minimise button of its own, and the opener is enabled again
  before the modal is destroyed, so another application is not activated.
- **`xui-d2d` input:** Tab no longer leaves an open dialog or reaches a widget
  that is disabled, covered or scrolled out of view, as on `xui-canvas`, and a
  handled Alt shortcut no longer beeps.
- **A key that `Ui::on_key` maps counts as handled**: `WidgetHost::deliver`
  returns `true` for it, so `D2dBackend` keeps it from Windows. Mapping Alt+F4
  or Alt+Space therefore replaces the system's action. A key nothing in an
  embedded app handles is no longer reported as handled, so those work there.
- **`xui-d2d` painting:** a drawing error that persists no longer repaints for
  ever, unchanged and hidden nodes are no longer repainted, and text
  measurements are cached.
- **The `xui-d2d` file picker** keeps a path with unpaired surrogates, and frees
  the path when it fails.
- **A raised container is no longer painted over its own children** on
  `xui-canvas` and `xui-d2d`, where `raise` moved only the container's node.
- **A tooltip in a nested container is kept inside the window** by its real
  position, not by its position within the container.
- **`Tabs::remove_page` drops the widgets of a layout page.** They were kept
  until the container went; the panel is no longer among the returned children.
- **`xui-d2d` measures centred text.** `measure_text` with a centred style
  returned a width of 0, so a `Toolbar` on Direct2D drew no labels beside its
  icons. The alignment no longer takes part in measuring.
- **A keyboard selection raises its message.** Up and Down on a `ComboBox`
  changed the selection without calling `on_select`, so an app showed one choice
  and acted on another; so did Up, Down, Home and End in a `TreeView`. Each real
  change now raises it once. A combo box choice, by key or click, also updates
  the field node's text. An app that moves the focus or re-selects inside
  `on_select` now does so on each arrow key.
- **`ColorPanel::on_change` hears keyboard nudges** on the colour field and the
  hue slider, which raised only `on_commit`.
- **Every one-line body `Label` now paints vertically centred in its box**,
  as titles and captions already did. At its natural height the text sits
  about `TEXT_PADDING` (4 dip) lower than before, which lines it up with the
  text of buttons beside it in a centred row; in a taller box (a row that
  stretches it, or an explicit height) it stays centred instead of hugging the
  top. Text containing a newline still starts at the top.
- **`ListView::ensure_visible` in a hidden tab page no longer scrolls past
  the rows.** A row asked for while the list has no size is remembered and
  scrolled into view the usual way (just enough) when the list gets its real
  size, and the offset is clamped so the view never starts past the end.
- **`ListView::set_model` no longer panics on the Direct2D backend.** The
  list held its state while it moved its scrollbar; Direct2D lays the window
  out before that call returns, which came back into the list ("RefCell
  already borrowed"). The state is now read first and released.

### Breaking changes

- `Backend::set_window_icon` takes a `&WindowIcon` instead of an `&Image`, and
  the runtime calls it right after `open_window` when the window has an icon.
  A custom backend matches on the icon (`WindowIcon` is `#[non_exhaustive]`)
  and uses `WindowIcon::closest` to pick an image; `OffscreenBackend::window_icon`
  returns the `WindowIcon`.
- **The native-control path is gone; xui paints every widget itself.**
  `ImplKind`, `Backend::supports` / `Ui::supports`, `Backend::set_cue` /
  `set_password` (and their `Ui` wrappers) and `Event::TextChanged` are
  removed. They existed for the old Win32 backend's hosted `EDIT` control;
  every current backend reported `Painted`, so no widget's behaviour changes.
  A custom backend drops its `supports` impl.
- **The winit backend opens windows in Daylight or Nightfall.** Instead of
  the flat `Theme::light()`, `WinitBackend::system_theme` now answers
  `Theme::daylight()`, or `Theme::nightfall()` when the platform reports dark
  mode (where it reports nothing, as on many X11 desktops, Daylight). The
  light look matches LazyOS's default light theme; LazyOS's dark mode still
  uses navy Midnight, which Nightfall shares its decoration and accent with.
  An app that calls `ui.set_theme` keeps the theme it sets. The Win32 backend
  is unchanged (flat light unless the app opts into `follow_system_theme`), so
  on Windows the same app now opens differently on the two backends.
- **`NodeSpec` has a new public field, `contained`.** Code that builds a
  `NodeSpec` with a struct literal must add it; `NodeSpec::new` and the
  builders are unchanged.
- **Widgets are built only through builders in layouts.** Every
  `Widget::new(ui, Rect, ..)` rect constructor of the portable widgets
  (`Button`, `Label`, `Edit`, `ListView::new`/`with_model`, `TreeView`,
  `GridView`, `IconView`, `Panel::new`/`plain`, `Split::row`/`column`,
  `Toolbar::new`/`empty`, `TopBar::new`, `Menu::bar`, `Separator::new`/
  `vertical`, `ColorPanel`, `ColorPicker`, `ColorField`, `HueSlider`,
  `RadioGroup`, `ScrollView`, `Tabs`, `GroupBox`, `FlowText`,
  `MaterialStatusBar`, ...) is now crate-private, and the `::auto`
  constructors are gone: use the `arrange` builders (`button("OK")`,
  `list()`, `tree_view()`, `panel(layout)`, `split(a, b)`, `toolbar()`,
  `menu_bar(..)`, ...) in a layout mounted with `Ui::root`/`mount`/`mount_in`,
  or `absolute()` with `.at(x, y, w, h)` where free placement is the point.
  `set_bounds` is gone from `Panel`, `ScrollView`, `Split`, `ColorPanel`,
  `ColorField` and `HueSlider` (layouts place them); `Control::new` stays for
  custom widgets, which implement `Placeable` and go in through
  `build(|ui| ..)`. Dialogs, menus' `Menu::context`, `Tooltip::attach` and
  `TaskDialog` keep their constructors.
- **Layouts take builders, not widgets.** `arrange` layouts hold widget
  builders (`label("...")`, `button("...").on_click(Msg::X)`, `edit()`,
  `list()`, `group(title, layout)`, `tabs().page(..)`, or `build(|ui| ...)`
  for any other widget), created at mount time with the right parent.
  Already-built widgets (by value, as a `Result`, or as `&Rc<W>`) and
  `arrange::widget` are gone: bind a `Handle<W>` instead.
  `Layout::spacing`/`margins` are now `gap` and `padding` and take plain
  numbers.
- **A nested row or column takes its natural size** along its parent's main
  axis instead of filling it; add `.fill(1)` where it should take the rest.
- **`Placeable::natural_size(ui, dpi)` is now `measure(ui, constraints)`**,
  with the DPI in `Constraints::dpi`; `layout::Leaf` gains `content`, and the
  tree's leaf callback takes `Constraints`.
- **Layouts re-flow on their own after a change, once per event.**
  `Ui::set_visible` no longer re-lays the window at once: like a text,
  icon, title or theme change, it marks the layouts dirty and they re-flow
  once the event being handled is done (before the next paint). Read a
  widget's new bounds in the same handler only after `ui.relayout()`, which is
  otherwise rarely needed now. `group(..)` returns a `GroupBuild` (bindable)
  instead of an `Entry`; `Insets::apply` keeps the result inside the rect
  when the insets are larger than it.
- **`xui-form`: a form nests at most `MAX_DEPTH` (16) levels, and
  `Form::to_ron` returns a `Result`.** The reader and the writer share the
  limit, so a form that is written always loads again. `load` reports a
  deeper node at its line and column; `to_ron` returns
  `WriteError::TooDeep` (or `WriteError::Unwritable`) instead of panicking or
  writing a file `load` rejects; `Form::validate` reports it and `describe`
  returns the new `BuildError::Limit`. `migrate::from_v1` re-loads its own
  output and returns the new `MigrateError::Write` when it does not match.
  Callers of `to_ron` handle the error; forms nested between 17 and about 30
  levels, which loaded before depending on their shape, no longer load. A
  container's content that is the default (omitted from a file) is no level.
  A format-1 form converts only up to seven nested containers: each takes
  two levels (itself and the layout of its content), so a deeper one is
  refused by `migrate`, naming the node.
- **`xui-form`: forms that validated before can fail now, and `render`
  refuses them.** `Form::validate` (and `xui-form check`) reports as errors a
  widget named `form` (`validate::RESERVED_NAMES`), a `selected` past the
  items or pages (a warning for a `ListView`, whose items a script may
  replace), a `min` above `max`, `array: 0`, `array` or `index` on a `Panel`,
  `Group` or `Tabs`, an `array` above `MAX_ARRAY` (1024) or an `index` at or
  past it, a length that is not finite or beyond `MAX_LENGTH` (32768), a
  `ProgressBar` `value` or `max` outside the `i32` range and a float
  property that is not finite. `xui-form render` now validates first and
  renders nothing for a form that has errors (warnings are printed and it
  goes on); `migrate` validates what it converted and refuses a result
  `check` would reject. `ValueType::accepts` refuses a float that is not
  finite, so a script write of `NaN` is a type mismatch.
- **`Split`'s `position` property is a `Dip`.** It was a `Float`; the generic
  property surface now has a design-unit type.

### Additions

- **Daylight and Nightfall themes.** `Theme::daylight()` is LazyOS's light
  widget theme (warm off-white gradients, rounded cards, gloss and a green
  accent glow), ported from its settings crate. `Theme::nightfall()` is its
  dark half: Midnight's decoration on near-neutral greys close to Windows 11's
  dark surfaces instead of navy, with the same green accent lightened.
- **`NodeSpec::contained`.** A node whose painter promises to stay inside its
  bounds gets no overdraw margin on the canvas backends: a change to it repaints
  its bounds alone, and what it draws outside them is cut. An ordinary
  neighbour's margin still reaches into it, so two contained nodes side by side
  leave each other alone. For a large picture redrawn every frame (a 3D view, a
  video) next to busy painters: in a 3840x2160 window, a new frame in a
  contained 3D pane beside three contained 2D views went from 172 ms of
  painting to 12 ms. The Win32 backend ignores it.
- **A region repaint skips shapes that miss it.** `SkiaCanvas` no longer
  rasterises a path, line or outline that lies wholly outside the clip, the
  reach or the rectangle being repainted; the pixels are the same, and a
  repaint of a sliver of a busy painter costs nearer the sliver.
- **Pointer lock for mouse-look.** `Ui::set_pointer_lock(id, bool)` hides and
  grabs the cursor and delivers `Event::PointerDelta { dx, dy }` (raw device
  pixels) to the node; buttons, wheel and keys still arrive. The backend ends
  the lock on focus loss, `Esc`, node removal and window close, sending
  `Event::PointerLockLost` for the first two; buttons and the wheel go to the
  locked node. `Backend::set_pointer_lock` defaults to a no-op.
  Implemented on `xui-canvas` (`Locked`, falling back to `Confined`); the
  offscreen and headless backends record it. `xui-win32` is not yet covered.

- **Native child surfaces for GPU rendering.** `Ui::set_native_surface(id,
  true)` gives a custom node a native child window of its own, and
  `Ui::native_surface(id)` hands it out, once made, as a `NativeSurface`: an
  `Arc` of anything with window and display handles that is `Send + Sync`, so a
  render thread can make a wgpu (or other) swap chain on it. Frames drawn in it
  never pass through the software composite. The winit backend keeps the
  window on the node's bounds, shows it only while the node is visible, wholly
  inside its clips and under no popup, passes its pointer input on to the node
  as if it fell there, and gives it the node's cursor, hidden during a pointer
  lock. Its handles are read on the event-loop thread and handed out on any
  thread; once its parent window closes they are refused. Win32 and X11 only:
  on Wayland and macOS `winit` makes a separate top-level window instead, so
  there, as on the offscreen and headless backends, `native_surface` stays
  `None` and the node keeps drawing through its painter. `xui-core` now depends
  on `raw-window-handle` for the traits alone. Example:
  `cargo run -p xui-canvas --example native_surface`.

- **A layout report's warnings are lines of their own, and CI checks them.**
  `Ui::layout_report()` writes each `!` warning on its own line under the
  node it is about, so a reader (or a script) finds one without parsing a
  node's text, which may hold a `!` of its own. `XUI_LAYOUT_REPORT=1` prints
  the report and a last `XUI_LAYOUT_WARNINGS:<n>` line from a headless run,
  and `scripts/snapshots.ps1`/`.sh` fail on a warning: every example's layout
  is checked headlessly (the `containers` overlay had no room left and the
  calculator's keypad was narrower than a button, both fixed).
- **The property surface is typed and described.** `xui_core::property::Value`
  gains `Enum`, `Color`, `Font`, `Dip` and `Image` (with a `Font` type and
  accessors), and `Properties::schema()` returns one `PropertyInfo` per
  property — its `PropertyType`, category, description and whether it is
  read-only — so a designer can build the right editor. `Label` gains a font
  override (`font(..)`, `set_font(..)`, `current_font()`, reported as a `Font`
  property: `Font.Size`/`Bold` on a label, G17's v1), `ColorPicker` reports
  its `color`, `IconView` reports `icon_size`, and `Split` reports `position`
  as a `Dip`.
- **The HTML views are placeable.** `xui-blitz::BlitzView` and
  `xui-litehtml::HtmlView` implement `Placeable`: a layout gives them their
  slot (`build(|ui| ...)` with `Rect::default()`), the view re-renders at that
  size, and a `BlitzView`'s scrollbar follows its right edge. Like the code
  editor and the rich-text editor they report no natural size of their own,
  so give them a `fill(1)` or a fixed size.
- **A layout entry can keep a width-to-height ratio.** `.aspect(16.0 / 9.0)`
  (on any entry) keeps the entry at the largest ratio-correct size that fits
  the space it is given, within its caps: the axis its sizing fixes keeps its
  extent and the other follows the ratio, the width leading when both are
  fixed. In an `absolute()` layout an `at(..)` position wins; an entry with no
  position sits at its natural size, which the ratio shapes. A `.lfm` form has
  the same `aspect` layout field (finite and positive; setting it beside an
  `at` warns), and `xui-form schema --json` reports it.
- **The canvas backends repaint only what changed.** `WinitBackend` and
  `OffscreenBackend` share one compositor and keep each window's frame between
  frames. A move, resize, show, hide, raise, destroy, clip, text or painter
  change marks the old and new places of the node (and everything inside it),
  an input event (a press, a release, a wheel step, a key, a character, a
  focus or capture change, the pointer leaving; not a plain pointer move)
  marks the node it was delivered to, handled or not (the random-input cost:
  mean damage about 49.8k px per frame against 24.0k with no rule), and
  `invalidate_rect`, which was ignored, is honoured; the window repaints only
  that damage (a list of at most eight rectangles; a resize, DPI or theme
  change and GL content repaint the whole window) and the windowed backend
  hands `softbuffer` only the repainted rows when `Buffer::age() == 1`,
  converting the whole frame otherwise (always, on X11, where an expose cannot
  be told from a redraw). An idle frame paints nothing and allocates nothing;
  at 1080p, with a card of about 30 widgets, an idle frame went from about 4 to
  6 ms to 0 ms and a card moved by one pixel from about 4 to 6 ms to about
  0.4 ms on the flat themes and about 2.6 ms on Midnight (release,
  `damage_bench`, a 20-thread desktop CPU; machine dependent).
  **A painter cannot draw outside its reach**: its bounds, trimmed to its
  ancestors' clips and grown by an overdraw margin of 8 design units (8 px at
  96 DPI, 12 at 144). The compositor clips every painter to it, in a frame of
  damage and of the whole window alike, so a label whose text overflows its
  node by more than the margin, or a shadow, is cut there (in every canvas
  frame, not only in repaints of damage); a widget that has to draw further
  out must give its node bounds that cover it. Lines, outlines and glows are
  now cut by a rectangular clip as fills are (they were not, so a scrolled
  checkbox's glow showed above its viewport). A stroke is centred on the edge
  of its rectangle, so a frame stroked under a clip of that same rectangle
  loses its outer half: the scroll view, the code editor and the paint canvas
  draw theirs outside their clip, and a widget that frames itself must too. For
  painters that stay within their reach the frames are bit-for-bit those of a
  whole-window repaint: the differential tests compare them after every step
  of seeded random operation sequences (at 96, 120, 144 and 192 DPI) and of
  scripted sessions of the real widgets on the light, dark and Midnight
  themes. `OffscreenBackend::inject` now delivers what the windowed backend
  delivers (`MouseLeave` to the node the pointer left, `KillFocus` and
  `SetFocus` on a press and on `Backend::focus`), so a snapshot of a focused
  widget shows what a window shows (a focus ring and caret, the active
  selection colour), and `Edit` and `NumberField` repaint on a focus change.
  New API: `OffscreenBackend::present` lends the frame and the rectangles
  repainted without a copy, `PresentedFrame`, and
  `OffscreenBackend::invalidate_window` for a test that changed what a painter
  draws behind the backend's back; `render` returns the image it did, for
  painters inside their reach. The winit present path is compile-checked, not
  run. See [Backends](docs/backends.md#repainting-only-what-changed).
- **A portable motion foundation, and the reduced-motion setting.**
  `xui_core::motion` adds `Easing` (linear, quadratic and cubic in/out/in-out,
  and the Windows Phone Toolkit's `ExpoIn`/`ExpoOut` with an `exponent`,
  default 6), `Tween` (`from`, `to`, `duration`, `delay`, `easing`; a pure
  `sample(elapsed)` and `is_finished`), and a `Clock` trait with a
  `ManualClock` for tests and headless runs. `xui-core` reads no clock and uses
  nothing that is unavailable on `wasm32` (not yet compiled for it in CI);
  `xui_canvas::MonotonicClock` is the real one.
  `Backend::prefers_reduced_motion()` (default `false`, so existing backends
  are unchanged) and `Ui::prefers_reduced_motion()` carry the system's
  animation setting: the Win32 backend and the windowed canvas backend read
  `SPI_GETCLIENTAREAANIMATION` on Windows; macOS and Linux report `false`, and
  `OffscreenBackend` reports `false` unless `set_prefers_reduced_motion` says
  otherwise.
  When it is set, motion resolves to a plain fade or an instant change and
  nothing loops. Per-node opacity and transform, a frame driver and widget
  animations are separate, later steps. See [Motion](docs/motion.md).
- **xui-blitz: a scrollbar and a context-menu event.** `BlitzView` draws the
  toolkit's vertical scrollbar along its right edge (a gutter the page is
  laid out beside, so it never covers content; drag the thumb or click the
  track), and a right click raises `BlitzViewEvent::ContextMenu { x, y,
  link, image }` with the absolute URLs of the link and picture under the
  pointer, for a host to offer Save Image As (`BlitzView::download`) or Open
  Link. `BlitzView::id` gives the view's node for placing the popup.

- **xui-blitz: a web view on the Blitz engine**, to replace both
  `xui-litehtml` and `xui-netsurf`. `BlitzView::builder(on_frame, on_event)`
  starts from HTML (`.html(..).base_url(..)`) or a URL (`.url(..)`); with
  `follow_links(false)` (the default) links and forms come back as
  `LinkClicked`, with `follow_links(true)` the view opens them. Pages load
  through the same `Fetcher`/`Downloader` contract `xui-netsurf` had (redirects
  are followed by the view), and it reports the title, URL, loading, status
  text, `LaunchUrl`, `CopyRequested`, fetch failures and downloads. Blitz
  (Stylo, Taffy, Parley; pinned from crates.io, not forked) brings CSS grid,
  `var()`, opacity, SVG, floats, overlay scrollbars, text selection and form
  fields; the theme's light or dark reaches `prefers-color-scheme`. MIT, no C,
  no `unsafe`. `scripts/engine-compare/` renders fixtures with litehtml,
  NetSurf, Blitz and Chrome and measures each engine's binary size.

- **xui-netsurf: what a browser needs from the view.** `NetSurfView` reports
  NetSurf's status line (`StatusChanged`: the link under the pointer, load
  progress) and links it cannot follow (`LaunchUrl`, e.g. `mailto:`), can
  `stop` a load, and downloads what NetSurf cannot show, or what
  `download(url)` asks for, through a host `Downloader` (`set_downloader`)
  with `DownloadStarted`/`DownloadProgress`/`DownloadFinished` events and
  `cancel_download`.

- **`Cursor::Busy`** is the busy (wait) pointer: `winit`'s `Wait` and Win32's
  `IDC_WAIT`. `Cursor` has no `#[non_exhaustive]`, so a backend that matches it
  exhaustively needs the new arm. `xui-netsurf` now maps NetSurf's pointer
  shapes (hand over links, I-beam over fields, busy while loading, the resize
  arrows) to cursors and applies them to its `NetSurfView`.

- **Declarative forms (`xui::form`, feature `form`).** The `xui-form` crate
  moves in from LazyRAD with a new file format: `.lfm` format 2 is a RON
  tree of layouts (`Row`, `Column`, `Wrap`, `Grid`, `Absolute`), containers
  (`Panel`, `Group`, `Tabs`) and widgets, whose plain serde types in
  `xui::form::model` also generate the `Catalog` schema. Defaults are
  omitted and the output is canonical and byte-stable; `load` reports a
  misspelt field or kind with a "did you mean". Control arrays
  (`Button(name: "digit", array: 10)`) share one handler that gets the
  index. `build`/`describe` produce the same `arrange` builders Rust code
  writes, and `Handlers` attaches closures by name. Format-1 TOML forms are
  converted by `xui_form::migrate` (feature `migrate`), not loaded at
  runtime. See [Forms](docs/forms.md) and `examples/form.rs`.
- **The `xui-form` tool** (`crates/xui-form-cli`): `check` (located errors
  with a "did you mean"), `render` (light and dark PNGs headlessly, with an
  optional script, layout overlay and layout report), `fmt`, `migrate`
  (format 1 to 2) and `schema --json`. See [Forms](docs/forms.md).
- **Rhai-scripted forms (`xui::script`, feature `rhai`).** The LazyRAD
  `xui-rhai` crate moves in as `xui-script`: `fn <control>_<event>`
  handlers, the `on_var` control resolver, `form.state`, the operation
  budget and located `ScriptError`s; a control array is a Rhai array
  (`digit[3].text`). Rhai is pinned to `=1.26.1` and stays out of the
  default build. See the calculator in `examples/script.rs`.
- **`layout::Placement`**: an absolute entry's rectangle and anchor in a
  shared cell (`LayoutExt::placement`, `Item::placement`), read each time the
  layout runs, so a designer or a script can move an entry after the mount.
- `TabsBuild::on_change_with`, for a page-change mapping that may raise
  nothing.

- **Declarative app setup.** `xui::app(title).size(w, h).run(|ui| ...)` opens
  a window on the default backend (or `xui_core::app` with `.backend(..)`),
  applies the backend's new `Backend::system_theme`, returns the first widget
  error, honours `XUI_DEMO_AUTOCLOSE_MS`, and with `XUI_SNAPSHOT=<dir>` saves
  light and dark screenshots headlessly. `Ui::root(layout)` keeps a layout
  for the window's lifetime, `Ui::every(ms, msg)` raises a message
  periodically, and `xui::prelude` brings builders, layouts, handles and
  widget types in.
- **Layout v2.** `grid([Track::Auto, Track::Fill(1)])` with column spans,
  per-entry `align`, `max_width`/`max_height`, a layout's `align`/`justify`,
  `group(title, layout)` (a `GroupBox` framing a layout), `Tabs` pages built
  from layouts (`Tabs::add_layout_page`), height-for-width measuring through
  `Constraints`, and `ListView::refresh_model` for live tables that keep their
  scroll position.
- **More containers.** `wrap()` breaks entries into lines, `scroll(layout)`
  scrolls a layout measured at the view's width (`ScrollView::set_layout`),
  `overlay()` and `stack()` layer entries (centred and stretched by default),
  and `absolute()` places entries `.at(x, y, w, h)` with an `.anchor(..)`
  against a `design_size`: the one home for free positions. The pure tree
  gains `Group::wrap`/`layered`/`absolute`, `Item::at`/`anchor` and
  `Group::measure`.
- **Layout debugging.** `Ui::layout_report()` dumps every mounted layout's
  tree and rectangles with `!` warnings for clipping, zero size, truncated
  text and overlap inside rows, columns, grids and wraps (from the pure
  `Group::trace`); `Ui::layout_rects()` and
  `Snapshot::with_layout_overlay()` outline them on a headless capture.
- **Every widget placeable.** `Toolbar`, `TopBar`, a `Menu` bar, `Split`,
  `GridView`, `FlowText` (height for width), `MaterialStatusBar`,
  `ColorField` and `HueSlider` measure a natural size from their content, and
  a button with an icon counts it (an icon-only one is square). Builders:
  `toolbar()`, `top_bar()`, `menu_bar(|menus| ..)`, `grid_view(..)`,
  `icon_view(..)`, `flow_text().run(..)`, `material_status_bar(..)`,
  `color_field(..)`, `hue_slider(..)` and `split(a, b)` (two layouts with a
  divider, `Split::set_layouts`). `development.md` makes `measure` a
  required step for a new widget.
- **Per-axis alignment and a fixed size.** `.align_x(..)`/`.align_y(..)`
  place an entry on one axis (a caption left-aligned and vertically centred
  in its grid cell), and `.size(w, h)` fixes both extents at once;
  `Item::align_x`/`align_y`/`size` in the pure tree. A `fill` item in a grid
  aligned within its row keeps its natural size instead of collapsing.
- **Builder gaps.** A `group(..)` can be bound and hidden as one unit (its
  content hides with it), `children` takes tuples of up to 24, a widget
  shared through `Rc<W>` is `Placeable` (place it with
  `build(move |_| Ok(rc))`), `button`/`toggle_button` take `.icon(..)` and
  `.tooltip(..)` (`Button::set_tooltip`, `ToggleButton::set_tooltip`) and
  `button` takes `.primary()`. `Ui::invalidate_layout` lets a custom widget
  ask for a re-flow.

- **More widgets in layouts.** `RadioGroup`, `TreeView`, `ColorPicker`,
  `ColorPanel`, `Panel` and `ScrollView` implement `Placeable` with a natural
  size from their content and the design tokens (a radio group stacks its
  options under the node a layout places; a scroll view and a tree re-lay
  their scrollbars when placed). New builders: `radio_group(&[..])`,
  `tree_view().rows(..)`, `color_picker(&colors)`, `color_panel()` and
  `panel(layout)` (`Panel::set_layout`); the prelude adds those widget types.
  `Layout::children` takes a `Vec` of any builder, layout or entry type.

- **Password fields.** `Edit::password(true)` masks a single-line field for a
  secret: it paints one bullet (U+2022) per character, with the caret,
  selection and clicks measured on the bullets; refuses copy and cut (paste and
  undo still work); treats the text as one word for Ctrl+arrows,
  Ctrl+Backspace/Delete and double-click; and reports its `text` property as
  bullets. `text()` and `on_change` still deliver the real text, and the cue
  still shows while it is empty. `Edit::is_password` reads the mode. On Win32
  the native `EDIT` gets `EM_SETPASSWORDCHAR` through the new
  `Backend::set_password` (a no-op by default) and `Ui::set_password`.
- **Midnight theme and decoration tokens.** `Theme::midnight()` is a navy dark
  theme with vertical gradients, bevelled cards and controls, round swatches
  and an accent glow on checked indicators. `Theme` gains `background_end`,
  `surface_end`, `bevel`, `shade`, `corner_radius` and `glow` (off in
  `light()`/`dark()`, which paint as before), and `theme::look` paints them.
  A `Theme` built as a struct literal must now set these fields.
- **Gloss, captions, plain panels and primary buttons.** `Theme::gloss`
  lightens a control face toward its top (Midnight's buttons, check boxes,
  radios and swatches); `Label::title` and `Label::caption` set a page title
  and an upper-case section caption (a rounded theme's `GroupBox` titles use
  the caption style); `Panel::plain` is a container that draws nothing;
  `Button::primary` marks the default action in the accent with a halo; on a
  decorated theme `IconView` highlights the whole tile like a selected row and
  `ColorPicker` draws glossy swatches ringed apart when selected.
- **Widgets draw on their container.** `Canvas::composites_parents` tells a
  painter whether its ancestors are already painted under it (true on
  `xui-canvas`, through `Surface::with_canvas_over_parents`); bundled widgets
  then skip their background fill, so labels, check boxes, radio groups and
  swatch rows no longer sit in `background`-coloured boxes inside a panel or
  scroll view. Win32 is unchanged.
- **`ToggleButton` icons.** `ToggleButton::icon`, `set_icon` and `clear_icon`
  mirror `Button`'s: any `IconRef` is drawn before the label, or centred in an
  icon-only button, in the label's colour (on-accent while checked, dimmed
  while disabled). Eighteen more Lucide outlines are vendored for a formatting
  toolbar: `Bold`, `Italic`, `Underline`, `Strikethrough`, `TextAlignStart`,
  `TextAlignCenter`, `TextAlignEnd`, `TextAlignJustify`, `ListOrdered`,
  `IndentIncrease`, `IndentDecrease`, `Heading1`, `Heading2`, `Heading3`,
  `TextQuote`, `Link`, `FileText` and `WrapText`. The `xui-rich-text` wordpad
  example's formatting row now uses them, with tooltips on the icon-only
  buttons and icons in the block-kind picker.
- **Editable rich text (`xui-rich-text`).** An optional, portable crate (also
  the `rich-text` feature of `xui`) with styled runs, paragraph formatting,
  headings, quotes, bullet and numbered lists, and inline or floating images.
  It is built in testable layers: an invertible-edit document model with
  history, a flow layout around floats, a UI-free `edit::EditorState` driven by
  `Command`s (with image resize handles), and a `RichTextEditor` view. Documents
  save as versioned JSON (`to_json`/`from_json`) and export to GFM Markdown
  (`to_markdown`, `ImageExport`).
- **`TextLayout::baseline`.** The distance from the top of a text layout to its
  first line's baseline, so runs of different sizes can sit on one baseline.
  The default is an approximation; backends may override it.
- **`HtmlView` has a vertical scrollbar.** The view draws xui-core's shared
  scrollbar along its right edge (same geometry, painter and theme tokens as
  `ScrollView`/`ListView`): drag the thumb, click the track to page. Before,
  the page scrolled only with the wheel and keys and showed no position. The
  bar's strip is always reserved, so the page lays out narrower by its width.
- **`xui-canvas` builds without a windowing system.** An on-by-default
  `winit-backend` feature gates `winit`, `softbuffer`, `glutin`, `glow`,
  `arboard`, the `windows` double-click metrics and `xui-gpu`; with
  `default-features = false` the crate is the software painter core over
  `xui-core`, `tiny-skia` and `cosmic-text` (`SkiaCanvas`, `Surface`,
  `measure_text`, `OffscreenBackend`), with `tests/deps.rs` guarding the
  dependency tree. It also gains in-memory fonts
  (`set_default_font`/`add_font`/`set_default_family`, which skip
  `load_system_fonts` and any file memory-mapping), per-line horizontal
  alignment for natural-width runs, and `Surface::pixels` for a clone-free
  present — everything a custom backend such as LazyOS needs.

- **Icon set (`xui-icons`).** An optional crate (also the `icons` feature of
  `xui`) with 36 multi-colour vector icons in four categories. `Icon` names an
  icon and `draw(canvas, icon, rect, &Palette)` draws it through the `Canvas`
  path calls, so `xui-canvas` rasterises it with `tiny-skia`. Two looks are
  vendored and the one you build is the only one compiled in: flat 90s "Global
  Village" (default, recolourable with `Palette`) and glossy Vista-style "Aero"
  (`--features aero`). SVG, PNG and `.ico` exports live under
  `crates/xui-icons/assets/<style>/`; `generate.py` compiles the SVGs to Rust.
- **Gradient paths on `Canvas`.** `Canvas::fill_path_linear` fills a path with a
  `PathGradient` (path-space end points, borrowed stops). `xui-canvas`
  implements it with `tiny-skia`; other backends fall back to the gradient's
  middle colour until they override it.
- **Portable spatial file explorer.** New `xui-explorer` crate: one window per
  open folder, an `IconView` listing (folders first, then files, grouped and
  sorted case-insensitively), a `StatusBar` summary, a context menu, Delete /
  Properties dialogs and `Delete` / `Alt+Enter` / `F5` shortcuts. All OS
  specifics sit behind two object-safe traits — `Platform` (list, symlink-aware
  metadata, delete, home) and `Launcher` — that mention only `Path`/`OsStr` and
  `io::Result`; a `testing::MemPlatform` backs every test so none touches the
  real disk, and the default `std-platform` feature supplies `StdPlatform` and
  `DesktopLauncher`. A target with its own filesystem and shell (such as LazyOS)
  implements the two traits plus a `Backend` and nothing else. Deletion never
  follows a symlink, refuses a filesystem root, always asks first and reports
  per-item failures; a shared path-to-window registry makes an already-open
  folder a no-op and closes the windows below a deleted folder.
- **Portable `IconView`.** `xui-core` gains `widget::IconView`, a virtualized
  Windows XP-style icon view: tiles of an icon plus up to three ellipsised text
  lines, flowed left to right and wrapped, with a scrollbar, three icon sizes
  (`IconSize::{Small, Medium, Large}` = 16/32/48 DIP, default `Large`),
  single/multi/range selection, hover/selected/focused/disabled states from
  semantic tokens, and pointer, keyboard, wheel and context interaction. It is
  backed by an `IconModel` and reuses `CellData`. It lives in `xui-core` and
  draws only through the `Backend` contract, so it runs on every backend — the
  software (`xui-canvas`) path included — with no new dependencies and no
  `unsafe`.
- **Global Village tiles and an open-folder flash in `xui-explorer`.** The
  explorer draws its tiles with `xui-icons` under the new default
  `village-icons` feature (a shared `FileClass` picks folder/image/music/
  archive/document; on a dark theme only the set's ink is retinted so outlines
  stay visible); with the feature off it falls back to the Lucide icons.
  Opening a folder, including one already open, shows its open icon for two
  seconds via a per-window list pruned by a single repeating timer that stops
  when idle and is stopped on window close.
- `IconModel::paint_icon` lets a model draw a multi-colour or app-drawn tile
  icon itself: `IconView` calls it for each visible tile first and falls back to
  the single-colour `IconModel::icon` when it returns `false`. `IconView::invalidate`
  repaints after a live appearance change.
- **Portable file open/save picker.** `xui-core` gains `widget::FileDialog`
  (open and save modes) with a constructor-closure API (`open_file`/`save_file`,
  `initial_dir`, `suggested_name`, `filter`, `require_existing`,
  `on_accept(PathBuf)`, `on_cancel`), keyboard navigation, type-to-filter,
  extension filtering and overwrite confirmation. It never writes: it lists
  directories through a new `FileSystem` seam (`StdFileSystem` uses only
  `std::fs`/`std::env`; an in-memory impl backs the tests) that a partial
  filesystem such as LazyOS can replace. `Backend::file_dialog` is a new
  optional hook — the default declines, so the portable themed modal is used
  everywhere and the app cannot tell which picker answered. No new
  dependencies, no `unsafe`. The notepad example's Open and Save As now use it
  instead of a typed-path prompt (#235).
- `xui-code-editor` gains `document`, a UI-free file model: line-ending detection
  and round-tripping (LF/CRLF), a preserved UTF-8 BOM, atomic saves (temp file,
  `sync_all`, rename, resolved symlinks, preserved permissions) and a
  revision-based dirty state, with `DocumentError` variants for I/O, invalid
  UTF-8 (with the byte offset), oversize files and non-files. `search` is a
  find/replace session over `find` for a thin UI, with match counts, the current
  index and capture-group replacement. `Editor` gains `revision` and
  `caret_line_col` accessors.
- `Ui::on_key` maps shortcut keys to the app's message ahead of the focused
  widget; the event still reaches the widget, so a shortcut must be a key the
  widget leaves unhandled. `Dialog::set_message` replaces a message/confirm
  dialog's body at run time.
- `xui-code-editor`'s `notepad` example is now a small cross-platform text
  editor: a menu bar, a find/replace bar, a status bar, keyboard shortcuts
  (Ctrl/Cmd, F3), unsaved-change confirmations, error dialogs and atomic saves,
  running on `xui_canvas::WinitBackend` on Windows, Linux and macOS. Open and
  Save As use the portable `FileDialog`; a path can also come from an argument.

- `xui-code-editor`: a reusable code-editor widget (rope buffer with undo, monospace view, find/replace, diagnostics markers, pluggable `Highlighter`, and the `rhai-syntax` feature for a Rhai lexer), moved from LazyRAD (#231). It copies and pastes through the backend's portable clipboard; `Editor::with_clipboard` overrides it.
- The shared scrollbar is public as `xui_core::widget::scrollbar` (#231): `ScrollBar` (vertical or horizontal, over a bar node), `Scroll`, and the geometry and painting helpers (`thumb`, `hit`, `offset_from_drag`, `paged_offset`, `paint_state`), so a custom widget that paints its own bar matches `ScrollView`, `ListView` and `TreeView`. `ScrollBar` is also re-exported from `xui_core::widget`.
- `Ui::clipboard_text` and `Ui::set_clipboard_text` are public.
- `Backend::set_window_icon(window, &Image)` sets a top-level window's icon from
  portable RGBA pixels (no-op by default). The canvas (`winit`) backend applies
  it with `Window::set_window_icon`, remembering an icon set before the native
  window exists; the Win32 backend converts it to an `Icon`; `OffscreenBackend`
  records it and exposes `window_icon(window)` for app tests.
- `xui-code-editor` indents like a modern code editor (#285): Tab advances to the next
  tab stop (display columns, so a tab character counts) and replaces a selection inside one line,
  Backspace in leading spaces goes back to the previous stop, Enter adds a level after
  `{`, `(` or `[` and splits a bracket pair onto three lines, and a closer typed on a
  whitespace-only line dedents it. The new `Options::smart_indent` (default on) gates
  the Enter and closer rules.
- `xui-code-editor` gains a language-agnostic completion popup (#287). The host
  implements `Completer` (a closure works) and passes it to `Editor::with_completer`;
  Ctrl+Space, a second identifier character, `.` and `::` open it, typing filters it,
  Enter/Tab/click accept it as one undo step. `Editor::is_completing`,
  `trigger_completion` and `close_completion` drive it from the host, and `EditorTheme`
  has popup colours.

### Fixes

- `xui-canvas` now delivers `Key::F5` to `Key::F12`; its keymap stopped at F4,
  so those keys never reached the app.
- `xui-canvas` no longer panics with `RefCell already borrowed` when a window's
  scale factor changes (moving it between monitors), and a captured-pointer
  move no longer holds the capture borrow while the handler runs.
- Menus close when the user clicks outside them on the canvas backends (the
  ones LazyOS uses): a bar menu, its submenus and a context menu dismiss on the
  `KillFocus` a press elsewhere sends to the open popup, unless the focus went
  to another node of the menu (the bar, a parent level) or the menu moved it
  itself. Pressing the open bar title still toggles its menu closed. A press
  where no node can take the focus (bare window, a drag region, the resize
  frame) now takes it from a popup surface that holds it, and from no other
  holder. New `Backend::focus_holder` (defaulted to `None`) names the node that
  holds the focus. A left press on a
  menu bar's empty area now also closes its open menu, on every backend.

- `xui-form` format 2 hardening (the minors of the first review): a length
  is finite and within `MAX_LENGTH` (32768) design units, so `load` rejects
  `width: 1e38` (two of them panicked `render` in a debug build) and
  `Form::to_ron` will not write one. The sums are not bounded by the limit
  (six `Button(array: 1024, width: 32768)` in a `Wrap(gap: 32768)` panicked
  `render --dpi 1024`), so `xui-core`'s stack, absolute, wrap and grid
  layouts saturate their pixel sums at `i32::MAX` instead of overflowing. A
  `ProgressBar`'s `value` and `max` are bounded to the `i32` range
  (`max: 4294967296` read back as 1). A `NaN` bound no longer panics a build
  (`f64::clamp` panics on one in a `Slider`): `ValueType::accepts` refuses a
  float that is not finite and the build falls back to the default for one.
  `validate` reports a widget named `form`
  (`validate::RESERVED_NAMES`), a `selected` past the items or pages and a
  `min` above `max`. `load` ignores a byte order mark, points a
  `#`-commented format-1 file at `migrate`, and locates `fill: -1` at its
  sign; `{index}` is also replaced in the items of a control array.
- `xui-form` tool: `check` goes on past a file it cannot read, `render`
  validates and refuses a form with errors (printing the diagnostics),
  `fmt` replaces a file in one step, leaves one it cannot load as it
  was and notes the comments it drops, `migrate` refuses `--out` the file it
  converts, and `schema --json` no longer leaks `$crate::model::` into field
  types. `*.lfm` is `eol=lf`
  in `.gitattributes`, so `fmt --check` holds in a Windows checkout.
- `xui-form migrate` builds a grid only where it lands on the format-1
  pixels. A grid is padded on every side, so the converted rectangles must
  leave at least the padding right of the last column and below the last row
  (two buttons filling a 144-wide window were squeezed to 67 and 53 wide);
  otherwise the layout stays `Absolute`. The content of a `Group` is inset by
  its frame and title, so it stays `Absolute` too (64-wide buttons in a group
  box were squeezed to 60); a `Panel`'s content, card or not, has the panel's
  whole rectangle and may still be a grid.
- `xui-form migrate` no longer drops nodes or overflows the stack on an invalid
  format-1 form. Names that are not unique, a `parent` that does not exist or
  is not a `Panel` or `GroupBox`, a parent cycle and a position that is not an
  integer are reported with their node (the new `MigrateError::Invalid`,
  listing `NodeProblem`s) and nothing is converted; unknown `[window]` and
  top-level keys are noted like `tab_index`. The grid detection uses checked
  arithmetic, so extreme coordinates no longer panic in debug builds, and the
  conversion visits each node once.
- `xui-form`: control arrays are bounded. `array` is at most
  `MAX_ARRAY` (1024) and an `index` is below it; `array: 0` and `array` or
  `index` on a `Panel`, `Group` or `Tabs` are validation errors, and
  `describe` refuses a form that breaks the cap or repeats a container
  (`BuildError::Limit`) instead of building it. Name clashes are checked by
  ranges, a build's name de-duplication is logarithmic rather than
  quadratic, and `xui-script` no longer grows an array to reach an element's
  index. `Button(array: 100000000)` took 770 MB to check.
- `xui-form`: `Form::to_ron` no longer panics near RON's recursion limit
  (40 nested v1 panels migrated to a panic, 20 to a file `check` rejected),
  and a hand-written form at the same depth is read and written alike. The
  deserialiser's stack use is bounded by the depth limit.
- `ColorPicker` now hit-tests in its own coordinates. Pointer events arrive relative to the node while `Ui::bounds` is relative to the parent, and the picker compared the two, so a picker not at the top-left of its container ignored every click and never showed hover. The same applied to the swatch grid inside `ColorPanel`.
- `xui-code-editor` now paints text when the highlighter emits no tokens
  (`PlainText`, the default). Previously `paint` drew only token spans, so a
  plain-text editor showed an empty grid; a tokenless line is now drawn as one
  plain token in the editor's text colour.
- The canvas backend no longer types the letter of a Ctrl (or Windows/Command) shortcut: `winit` reports Ctrl+C with the text "c", which was delivered as a `Char` after the shortcut, so copy and paste also inserted a letter. Ctrl+Alt (AltGr) still types.
- The canvas (`winit`) backend delivers typed text for keys that have no portable
  `Key` code: punctuation, symbols and accented letters (`;`, `{`, `é`, AltGr
  combinations on non-US layouts) were dropped entirely, so they could not be
  typed in any text widget.
- The canvas (`winit`) backend now synthesizes `Event::MouseDoubleClick` from a
  second press of the same button, within the platform's double-click time and
  distance of the first, on the same widget, producing the same
  `Down, Up, DoubleClick, Up` sequence as the Win32 backend
  (`WM_*BUTTONDBLCLK`); a third quick press starts a new sequence (#219).
- A modal `Dialog`/`TaskDialog` now dims the content behind it with a translucent
  scrim (`Theme::scrim`: black at 40% alpha in light mode, 55% in dark) instead
  of painting the window an opaque grey. On compositing backends (canvas) the
  app stays visible through the backdrop; the Win32 backend's separate child
  windows do not composite the scrim over sibling windows. Either way the scrim
  still blocks input to the widgets behind it (#221).
- `TopBar` lays its items out and hit-tests them in node-local coordinates, so a
  bar anywhere other than the window origin responds to clicks, hovers and
  slider drags (#157).
- The canvas `OffscreenBackend` no longer holds the window state while painters
  run, so a `ListView`/`TreeView` scrollbar (which reads the DPI during paint)
  composites instead of panicking; a regression test covers a parent-placed
  list's scrollbar thumb tracking its offset (#158).
- A test guards that `Decorations::None` asks `winit` for an undecorated window
  on Windows, so the app's own caption is the only chrome (#150).
- `StatusBar` no longer lets a part's text overflow past its divider into the next part: it is now clipped and end-ellipsized the same way `ListView`'s header cells are (#186).
- `ListView`'s header now reserves room for the sort arrow, so a long sorted-column title is ellipsized before the arrow instead of drawn underneath it (#187).
- Dragging a `Split` divider now tracks the cursor 1:1 instead of jumping: the drag delta is computed in the split's own coordinates (the divider-local point plus the divider's current origin), which do not move as the divider is resized, rather than in the moving divider's local coordinates (#220).

### Changes

- **`Toolbar` is now compact by default.** Buttons are packed from the left and each is only as wide as its content: an icon-only button is square (as wide as the strip is tall), a labelled one is icon, gap, measured label and padding, and the space right of the last item stays empty. The divider that was drawn between every cell is gone; group items with the new `Toolbar::separator()`, a thin non-clickable line that takes room but no item index, so `on_click` indices are unchanged. Items that do not fit are clipped at the right edge (no overflow menu yet). Call `Toolbar::fill()` to get the previous equal split of the whole width. Painting and hit-testing share one layout function (#217).

### Features

- `xui-core`: `Image::into_pixels` gives the pixel buffer back, and `xui-canvas`'s image cache writes an evicted upload over the next one of the same size, so a producer of one image per frame (a software renderer, a video player) allocates no buffer per frame once its first few are in flight.
- **`Edit` now has the standard Windows CUA keyboard and selection.** Shift+Left/Right/Home/End extend a selection, Ctrl+Left/Right move by word (adding Shift extends by word), Ctrl+A selects all, Ctrl+Backspace/Ctrl+Delete delete a word, and typing replaces the selection. Ctrl+Z/Ctrl+Y undo and redo with a typing run grouped into one step, and Ctrl+C/Ctrl+X/Ctrl+V plus Shift+Delete/Shift+Insert use a new portable clipboard. A mouse drag selects and a double-click selects a word; the selection is highlighted with theme tokens and the text scrolls so the caret stays visible. The pure edit model lives in `xui-core/src/widget/edit/model.rs` with thorough unit tests (#222).
- **Portable text clipboard.** `Backend` gained `clipboard_text`/`set_clipboard_text`, defaulting to an in-process store so the headless and offscreen backends (and tests) support copy and paste. `Win32Backend` uses the existing Win32 clipboard, and the canvas/winit backend uses the OS clipboard through `arboard` (a new, text-only dependency; its default `image-data` feature is off) (#222).

- `ListView` rows can carry a leading icon: `ListModel::icon(row)` returns an optional `IconRef` (a `Lucide` outline, `Icon` or `Glyph`) drawn before the first column's text in the row's text colour; rows without one are laid out as before (#209).
- `Menu` entries can carry a leading icon: `MenuScope::icon(icon)` gives the entry just appended any `Into<IconRef>`, drawn in an icon column of bar dropdowns and context menus in the entry's text colour (dimmed when disabled); popups with no icons are unchanged (#211).
- `ComboBox` items can carry a leading icon: `ComboBox::item_icon(index, icon)` takes any `Into<IconRef>`, and `set_item_icon(index, Some(icon.into()))` sets or `set_item_icon(index, None)` clears one at runtime; it is drawn before the item's text in the dropdown list and in the closed box for the selected item, in the text colour (#210).
- **One public Lucide icon API.** The vendored outlines generate a public
  `xui_core::icon::Lucide` enum (one variant per SVG), `IconRef` unifies it with
  the legacy `Icon`/`Glyph` sets, and `xui_core::icon::draw_icon` is the single
  drawing entry point. `Button::icon`, `Toolbar` items, `TreeRow`/`RowIcon` and
  `TopBar` now accept any `Into<IconRef>`, while the existing `Icon` and `Glyph`
  callers keep compiling. The icon set grew from 25 to 75 icons; adding one is
  dropping its SVG into `crates/xui-core/assets/lucide/` and re-running
  `generate.py`.
- `arrange`: `ListView` and `StatusBar` are now `Placeable`, so they can be mounted in `row()`/`column()` layouts and reflow with the window (`ListView::auto`, `StatusBar::auto`); a mounted list re-lays its scrollbar against its new bounds (#181).

### Breaking

- `Theme` gained a `scrim: Rgba` field for the modal backdrop, so a full struct
  literal of the palette must set it (#221).
- `RowIcon` gained an `Icon(IconRef)` variant, so an exhaustive match on it must
  handle it; `Button::set_icon` now takes `Option<impl Into<IconRef>>`
  (`Button::clear_icon` removes the icon; a bare `None` needs a type
  annotation).
- **The Win32-native widget layer is removed.** `xui-win32` no longer has
  `controls`, the `column!`/`row!`/`tabs!` layout tree, `xui_win32::run_app(
  WindowSpec, ...)`, the strip menu, material status/top bars, `TitleBar`,
  `Shortcut`, or the UI Automation bridge for those controls. `xui-win32` is now
  the `Win32Backend` implementation of `xui-core`'s `Backend` (Direct2D/DirectWrite
  painting, GDI fallback) plus its low-level platform layer. See
  [the migration note](docs/migration-win32ui-to-xui.md). The last commit with the
  old layer is tagged `pre-win32ui-controls-removal`.
- **The `xui` umbrella's default feature is now `canvas`**, and the `win32`
  feature is renamed `d2d`. The umbrella's bare names are always the portable
  `xui-core` widgets.
- `Win32Backend` has no Windows UI Automation support yet (#169).
- `xui-litehtml`'s `HtmlView` is now a portable custom-painted node: `HtmlView::new` takes a `&Ui` and bounds, paints through `Canvas`, and shapes text through the new `Ui::text_shaper` (#168).
- `xui-litehtml` is cross-platform: no `cfg(windows)` gate, no `xui-win32` dependency. Ctrl+C now raises `HtmlViewEvent::CopyRequested(text)` instead of writing the Win32 clipboard (#179).
