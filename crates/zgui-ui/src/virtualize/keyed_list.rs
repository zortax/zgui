//! A long list of keyed rows of any height, of which only the visible part exists.

use std::hash::Hash;
use std::rc::Rc;

use zgui::prelude::*;
use zgui::reactive::LocalStorage;
use zgui::{component, view};

use crate::virtualize::keyed::KeyedVirtualize;
use crate::virtualize::style::KeyedVirtualListStyle;

/// What the keyed list's rules are installed under.
const SHEET: &str = "zui-keyed-virtual-list";

/// A list of keyed rows of any height that costs about as much as the rows in its scrollport.
///
/// The counterpart of [`VirtualList`](crate::virtualize::VirtualList) for rows that differ in
/// height, built on [`KeyedVirtualize`]. Each item is drawn by `row` and identified by `key`, so an
/// item inserted before the visible ones builds nothing and moves nothing on the screen. A row
/// is counted at `estimate` until it has been built once, and at its measured height from then on.
///
/// ```
/// use zgui::prelude::*;
/// use zgui::reactive::RwSignal;
/// use zgui::{component, view};
/// use zgui_ui::prelude::*;
///
/// /// A chat log that opens at its newest line and follows new ones.
/// #[component]
/// fn Log() -> impl IntoView {
///     let lines = RwSignal::new_local(vec![(1_u64, "hello".to_string())]);
///     view! {
///         KeyedVirtualList(
///             items = lines,
///             key = |line: &(u64, String)| line.0,
///             row = |line: (u64, String)| view! { text {{line.1}} },
///             estimate = 24.0,
///             stick_to_end = true,
///             label = "Log"
///         )
///     }
/// }
/// ```
///
/// Each row is a list item that carries its position in the whole list, as in [`VirtualList`].
///
/// [`VirtualList`]: crate::virtualize::VirtualList
#[component]
pub fn KeyedVirtualList<T, K, KF, V, F>(
    /// The items, in order.
    #[prop(into)]
    items: Signal<Vec<T>, LocalStorage>,
    /// The key of an item, unique in the list.
    key: KF,
    /// What one row looks like.
    row: F,
    /// The height of a row that has not been built yet, in CSS pixels.
    #[prop(into, default = Signal::stored_local(32.0))]
    estimate: Signal<f32, LocalStorage>,
    /// How many rows beyond each edge of the port to build.
    #[prop(default = 4)]
    overscan: usize,
    /// Whether the list starts at its end and follows it while items arrive.
    #[prop(optional)]
    stick_to_end: bool,
    /// What the list is called, for a reader.
    #[prop(into, optional)]
    label: Option<String>,
    /// Where to record the scroll container, for a caller that wants to scroll it.
    #[prop(optional)]
    node_ref: Option<NodeRef>,
    /// Classes merged after the list's own.
    #[prop(into, optional)]
    class: Classes,
    /// Anything else the caller forwarded.
    #[prop(attrs)]
    attrs: Attrs,
) -> impl IntoView
where
    T: Clone + 'static,
    K: Clone + Eq + Hash + 'static,
    KF: Fn(&T) -> K + 'static,
    V: IntoView + 'static,
    F: Fn(T) -> V + 'static,
{
    install_stylesheet(SHEET, KeyedVirtualListStyle::CSS);
    let viewport = node_ref.unwrap_or_default();
    let content = NodeRef::new();
    let key = Rc::new(key);
    let keys = {
        let key = Rc::clone(&key);
        Signal::derive_local(move || items.with(|items| items.iter().map(&*key).collect()))
    };
    let seen = KeyedVirtualize::new(
        viewport,
        content,
        keys,
        move |_: &K| estimate.try_get().unwrap_or(32.0),
        overscan,
    );
    let seen = if stick_to_end {
        seen.stick_to_end()
    } else {
        seen
    };
    let row = Rc::new(row);

    let mut semantics = A11yBinding::new(Role::List);
    if let Some(text) = label {
        semantics = semantics.label(text);
    }
    let own = Attrs::new()
        .class_toggle(zgui::view::ClassName::new("zui-keyed-virtual-list"), true)
        .a11y_from(semantics);

    let shown = move || {
        let window = seen.window();
        items.with(|items| {
            let end = window.end().min(items.len());
            items[window.first.min(end)..end].to_vec()
        })
    };
    let row_key = Rc::clone(&key);

    view! {
        scroll(node_ref = viewport, class = KeyedVirtualListStyle::CLASS, {..own}, {..attrs}, class = class) {
            box(
                class = "zui-keyed-virtual-list__pane",
                node_ref = content,
                style:padding-top = move || Some(format!("{}px", seen.window().lead)),
                style:padding-bottom = move || Some(format!("{}px", seen.window().trail))
            ) {
                for item in shown, key = move |item: &T| (*row_key)(item) {
                    Row(
                        id = (*key)(&item),
                        item = item,
                        seen = seen,
                        keys = keys,
                        row = Rc::clone(&row),
                        {..Attrs::new()}
                    )
                }
            }
        }
    }
}

/// One row of a [`KeyedVirtualList`], carrying where it sits in the whole list.
#[component]
fn Row<T, K, V, F>(
    /// The key of the item.
    id: K,
    /// The item.
    item: T,
    /// The list's window.
    seen: KeyedVirtualize<K>,
    /// The keys of every item.
    #[prop(into)]
    keys: Signal<Vec<K>, LocalStorage>,
    /// What builds the row's content.
    row: Rc<F>,
    /// Anything else the caller forwarded.
    #[prop(attrs)]
    attrs: Attrs,
) -> impl IntoView
where
    T: Clone + 'static,
    K: Clone + Eq + Hash + 'static,
    V: IntoView + 'static,
    F: Fn(T) -> V + 'static,
{
    let node = seen.measure(id.clone());
    let semantics = A11yBinding::new(Role::ListItem).step(move |a11y| {
        let window = seen.window();
        let (index, total) = keys
            .try_with(|keys| {
                let end = window.end().min(keys.len());
                let start = window.first.min(end);
                let index = keys[start..end]
                    .iter()
                    .position(|candidate| *candidate == id)
                    .map_or(start, |within| start + within);
                (index, keys.len())
            })
            .unwrap_or_default();
        a11y.set_position(index + 1, total.max(index + 1))
    });
    let own = Attrs::new()
        .class_toggle(
            zgui::view::ClassName::new("zui-keyed-virtual-list__row"),
            true,
        )
        .a11y_from(semantics);

    view! { box(node_ref = node, {..own}, {..attrs}) {{row(item)}} }
}
