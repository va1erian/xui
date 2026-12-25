#![forbid(unsafe_code)]

//! What the front layer asks a backend to create: a [`NodeKind`] and its
//! [`NodeSpec`].

use crate::geometry::Rect;

use super::{WidgetId, WindowId};

/// What a new node is parented to: the window directly, or an existing node
/// (a [`Panel`](NodeKind::Panel), [`ScrollView`](NodeKind::ScrollView) or
/// [`Tabs`](NodeKind::Tabs) container).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParentRef {
    /// A direct child of the window.
    Window(WindowId),
    /// A child of another node.
    Widget(WidgetId),
}

impl ParentRef {
    /// The parent node, or `None` for a direct child of the window.
    pub fn widget(self) -> Option<WidgetId> {
        match self {
            ParentRef::Widget(id) => Some(id),
            ParentRef::Window(_) => None,
        }
    }
}

impl From<WindowId> for ParentRef {
    fn from(window: WindowId) -> ParentRef {
        ParentRef::Window(window)
    }
}

impl From<WidgetId> for ParentRef {
    fn from(widget: WidgetId) -> ParentRef {
        ParentRef::Widget(widget)
    }
}

/// The kind of widget a backend should create.
///
/// This is the portable vocabulary of the widget layer. Every node is a region
/// the front layer paints: xui draws its own widgets rather than hosting
/// native controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// A plain container with no behaviour of its own.
    Container,
    /// A static text label.
    Label,
    /// A push button.
    Button,
    /// A check box.
    CheckBox,
    /// A radio option belonging to a group.
    Radio,
    /// A group box drawn around related widgets.
    GroupBox,
    /// A horizontal or vertical divider line.
    Separator,
    /// A range progress indicator.
    ProgressBar,
    /// A draggable range control.
    Slider,
    /// A single-line text-entry field.
    Edit,
    /// A multi-line text area.
    MultilineEdit,
    /// A numeric field with steppers.
    NumberField,
    /// A drop-down list.
    ComboBox,
    /// A virtualized report list.
    ListView,
    /// A lazy keyed tree.
    TreeView,
    /// A tool strip.
    Toolbar,
    /// A paged tab strip.
    Tabs,
    /// A window status bar.
    StatusBar,
    /// A scrollable viewport.
    ScrollView,
    /// A scrolling panel of standard controls.
    Panel,
    /// An application-defined owner-drawn widget.
    Custom,
}

/// Per-kind creation options that do not fit the common fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NodeOptions {
    /// No extra options.
    #[default]
    None,
    /// An [`Edit`](NodeKind::Edit) field's shape.
    Edit {
        /// Whether the field accepts multiple lines.
        multiline: bool,
        /// Whether the text is masked.
        password: bool,
    },
    /// A [`Button`](NodeKind::Button) that activates on Enter.
    DefaultButton,
    /// Whether arrow keys are handled by the widget rather than navigating.
    CaptureArrowKeys,
}

/// A backend-neutral description of a node to create.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSpec {
    /// What to create.
    pub kind: NodeKind,
    /// The initial bounds, in device pixels.
    pub bounds: Rect,
    /// The initial text, if the kind shows one.
    pub text: String,
    /// Extra per-kind options.
    pub options: NodeOptions,
    /// Whether the node starts visible.
    pub visible: bool,
    /// Whether the node starts enabled.
    pub enabled: bool,
    /// Whether the node takes part in the Tab order.
    pub tab_stop: bool,
    /// Whether the widget handles Tab and Shift+Tab itself (a code editor
    /// indents with them).
    ///
    /// A backend that moves the focus on Tab must deliver Tab to this node
    /// instead while it has the focus, like Win32's `DLGC_WANTTAB`. Ctrl+Tab and
    /// Alt+Tab are not affected.
    pub wants_tab: bool,
    /// Whether the node is a transient popup surface that floats above every
    /// other node in its window (a menu or combo drop-down).
    ///
    /// It is a node of its window like any other: it cannot overhang the window,
    /// and its widget raises it and paints its shadow. The flag tells a backend
    /// two things. A press where no node can take the focus, and the window
    /// losing the focus, take the focus from a popup that holds it (`KillFocus`),
    /// which is how the popup learns to close. And a native surface under a
    /// visible popup is hidden, as the popup is drawn below it.
    pub popup: bool,
    /// Whether the node's painter draws only inside its bounds, with nothing
    /// (no focus ring, glow or outline) spilling past them.
    ///
    /// A software compositor otherwise lets a painter draw a little past its
    /// bounds, and so repaints a margin around every change, which takes in the
    /// painters of whatever sits next to it. A contained node gets no margin: a
    /// change to it repaints its bounds and nothing more, and what its painter
    /// draws outside them is cut away. An ordinary neighbour's margin still
    /// reaches into it, as that neighbour may draw there, so two contained nodes
    /// side by side leave each other alone. The flag is about the node's own
    /// painter: its children keep their margin. For a large picture redrawn
    /// often, such as a video or a 3D view, beside other busy painters. A backend
    /// may ignore the flag.
    pub contained: bool,
    /// Whether the node's picture does not depend on the input it receives: it
    /// has no hover, pressed or focused look, and repaints itself when it does
    /// change.
    ///
    /// After delivering a press, a key, a focus change or the pointer leaving,
    /// a backend repaints the target's whole area, so a widget that changes
    /// its look and forgets to invalidate cannot leave old pixels behind. For
    /// a large node that only catches input (a modal scrim covers the window)
    /// that repaints everything under it each time the pointer moves off it
    /// onto a button. A steady node is left alone. A backend may ignore the
    /// flag.
    pub steady: bool,
    /// Whether the node, while it shows, keeps input from everything painted
    /// before it in the window, or in the node it is in: the scrim of a dialog.
    ///
    /// Covering those nodes does that by itself, except for a detached one
    /// ([`Backend::set_detached`](super::Backend::set_detached)), which has a
    /// window of its own. A backend that has those keeps input from them, and
    /// hides the ones that would lie over what the scrim is for.
    pub modal: bool,
}

impl NodeSpec {
    /// A visible, enabled node of `kind` at `bounds` with no text.
    pub fn new(kind: NodeKind, bounds: Rect) -> NodeSpec {
        NodeSpec {
            kind,
            bounds,
            text: String::new(),
            options: NodeOptions::None,
            visible: true,
            enabled: true,
            tab_stop: false,
            wants_tab: false,
            popup: false,
            contained: false,
            steady: false,
            modal: false,
        }
    }

    /// Sets the node's initial text.
    pub fn text(mut self, text: impl Into<String>) -> NodeSpec {
        self.text = text.into();
        self
    }

    /// Sets the node's extra options.
    pub fn options(mut self, options: NodeOptions) -> NodeSpec {
        self.options = options;
        self
    }

    /// Includes the node in the Tab order.
    pub fn tab_stop(mut self) -> NodeSpec {
        self.tab_stop = true;
        self
    }

    /// Marks the widget as handling Tab and Shift+Tab itself (a code editor
    /// indents); a backend that moves focus on Tab must deliver Tab to this
    /// widget instead while it has focus. Ctrl+Tab / Alt+Tab are not affected.
    /// See [`NodeSpec::wants_tab`].
    pub fn wants_tab(mut self) -> NodeSpec {
        self.wants_tab = true;
        self
    }

    /// Creates the node as a transient popup surface that floats above the
    /// window's other nodes. See [`NodeSpec::popup`].
    pub fn popup(mut self) -> NodeSpec {
        self.popup = true;
        self
    }

    /// Promises the painter stays inside the node's bounds. See
    /// [`NodeSpec::contained`].
    pub fn contained(mut self) -> NodeSpec {
        self.contained = true;
        self
    }

    /// Promises the node's picture does not depend on input. See
    /// [`NodeSpec::steady`].
    pub fn steady(mut self) -> NodeSpec {
        self.steady = true;
        self
    }

    /// Keeps input from what the node is painted over. See
    /// [`NodeSpec::modal`].
    pub fn modal(mut self) -> NodeSpec {
        self.modal = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_tab_is_off_by_default_and_set_by_the_builder() {
        let spec = NodeSpec::new(NodeKind::Custom, Rect::default());
        assert!(!spec.wants_tab);
        assert!(spec.wants_tab().wants_tab);
        let both = NodeSpec::new(NodeKind::Custom, Rect::default())
            .tab_stop()
            .wants_tab();
        assert!(both.tab_stop && both.wants_tab);
    }
}
