//! The whole of the node-tree seam, answered by the document.

use std::rc::Rc;

use zgui_dom::NodeKind;
use zgui_interned::{AttrName, ClassName, CustomPropertyName, ElementName, Ident};
use zgui_view::{
    Dom, EventCx, ListenerId, NodeId, ObservationHandle, ObservationSink, Observed, OverlayLayer,
};
use zgui_vocab::{EventKind, ListenerOptions, PropKey, PropValue, Semantics, UiState};

use crate::dom::DocumentDom;

impl Dom for DocumentDom {
    fn create_element(&self, name: ElementName) -> NodeId {
        self.create(NodeKind::Element, name)
    }

    fn create_text(&self, data: &str) -> NodeId {
        let node = self.create(NodeKind::Text, ElementName::new("#text"));
        if !data.is_empty() {
            self.write_text(node, data);
        }
        node
    }

    fn create_marker(&self) -> NodeId {
        self.create(NodeKind::Marker, ElementName::new("#marker"))
    }

    fn set_text(&self, node: NodeId, data: &str) {
        self.write_text(node, data);
    }

    fn text_is(&self, node: NodeId, data: &str) -> bool {
        self.holds_text(node, data)
    }

    fn insert(&self, parent: NodeId, child: NodeId, before: Option<NodeId>) {
        self.link(parent, child, before);
    }

    fn detach(&self, node: NodeId) {
        self.unlink(node);
    }

    fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.parent_of(node)
    }

    fn children(&self, node: NodeId) -> Vec<NodeId> {
        Self::children(self, node)
    }

    fn is_live(&self, node: NodeId) -> bool {
        self.live_index_of(node).is_some()
    }

    // Every writer from here down resolves through `live_index_of` and quietly does nothing when
    // the node is gone, rather than insisting it is still there. A binding's effect can fire one
    // frame after its element was removed — the record drops when the frame ends, the scope that
    // owns the effect only a moment later — and a write to an element that no longer exists has
    // nothing to update. Unwinding instead would poison the document mid-batch, turning one stale
    // write into a window that can never change again. Creation and insertion stay strict: putting
    // a child under a parent that is gone is not a late echo of anything, it is a bug worth
    // hearing about where it happened.
    fn set_attribute(&self, el: NodeId, name: AttrName, value: Option<&str>) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        // The document keeps `id` and `class` in the node record, which is where selectors read
        // them. An empty `id` names nothing, so it clears the identifier.
        match name.as_str() {
            "id" => {
                let id = value.filter(|value| !value.is_empty()).map(Ident::new);
                self.edit(|edit| edit.set_id(el, id));
            }
            "class" => {
                let classes: Vec<ClassName> = value
                    .unwrap_or_default()
                    .split_ascii_whitespace()
                    .map(ClassName::new)
                    .collect();
                self.edit(|edit| edit.set_classes(el, &classes));
            }
            _ => {
                let stored = value.map(Into::into);
                self.edit(|edit| edit.set_attribute(el, name, stored));
            }
        }
        self.note_attribute(el, name, value);
    }

    fn set_classes(&self, el: NodeId, classes: &[ClassName]) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        self.edit(|edit| edit.set_classes(el, classes));
    }

    fn toggle_class(&self, el: NodeId, class: ClassName, on: bool) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        self.edit(|edit| {
            if on {
                edit.add_class(el, class);
            } else {
                edit.remove_class(el, class);
            }
        });
    }

    fn set_style_text(&self, el: NodeId, css: Option<&str>) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        self.edit(|edit| edit.set_inline_style(el, css));
    }

    fn set_style_property(&self, el: NodeId, property: &str, value: Option<&str>) {
        let Some(index) = self.live_index_of(el) else {
            return;
        };
        let applied = self.edit(|edit| edit.set_style_property(index, property, value));
        if !applied {
            tracing::warn!(
                property,
                value,
                "dropped an inline declaration: no such property, or the value does not parse for it"
            );
        }
    }

    fn set_custom_property(&self, el: NodeId, property: CustomPropertyName, value: Option<&str>) {
        let Some(index) = self.live_index_of(el) else {
            return;
        };
        let applied = self.edit(|edit| edit.set_custom_property(index, property, value));
        if !applied {
            tracing::warn!(
                property = property.as_str(),
                value,
                "dropped a custom property: the value does not parse"
            );
        }
    }

    fn set_ui_state(&self, el: NodeId, state: UiState, on: bool) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        self.edit(|edit| edit.set_state(el, state, on));
    }

    fn set_custom_state(&self, el: NodeId, name: Ident, on: bool) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        self.edit(|edit| edit.set_custom_state(el, name, on));
    }

    fn set_property(&self, el: NodeId, property: PropKey, value: PropValue) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        let value = (!value.is_unset()).then_some(value);
        self.edit(|edit| edit.set_property(el, property, value));
    }

    fn set_semantics(&self, el: NodeId, semantics: Option<&Semantics>) {
        let Some(el) = self.live_index_of(el) else {
            return;
        };
        let semantics = semantics.cloned();
        self.edit(|edit| edit.set_semantics(el, semantics));
    }

    fn add_listener(
        &self,
        el: NodeId,
        event: EventKind,
        options: ListenerOptions,
        handler: Rc<dyn Fn(&mut EventCx<'_>)>,
    ) -> ListenerId {
        let index = self.index_of(el);
        let id = self.edit(|edit| edit.add_listener(index, event, options));
        self.handlers().borrow_mut().insert(id, el, handler);
        ListenerId::new(id.get())
    }

    fn remove_listener(&self, el: NodeId, listener: ListenerId) {
        let id = zgui_dom::side::listeners::ListenerId::new(listener.get());
        // A registration outlives its element in the ordinary course of things. The guard that owns
        // one is dropped when the scope that installed it is disposed of, and disposing of a
        // subtree — an overlay closing, a window shutting down — removes the nodes first. The
        // element's own listener table went with it, so there is nothing left to take the
        // registration out of, and insisting on a live node here turns every teardown into a panic.
        //
        // The handler is released either way. That is the half that does not live in the document,
        // and skipping it for a departed node would leak the closure and everything it captured.
        if let Some(index) = self.live_index_of(el) {
            self.edit_unless_poisoned(|edit| edit.remove_listener(index, id));
        }
        self.handlers().borrow_mut().remove(id);
    }

    fn overlay_root(&self, of: NodeId, layer: OverlayLayer) -> NodeId {
        debug_assert!(of.belongs_to(self.document_id()));
        self.roots().layer(layer)
    }

    fn root(&self, of: NodeId) -> NodeId {
        debug_assert!(of.belongs_to(self.document_id()));
        self.roots().root()
    }

    fn text_content(&self, node: NodeId) -> String {
        Self::text_content(self, node)
    }

    fn observe(&self, node: NodeId, what: Observed, sink: ObservationSink) -> ObservationHandle {
        let index = self.index_of(node);
        let (registration, mask) = self.observations().borrow_mut().add(node, what, sink);
        self.edit(|edit| edit.set_observed(index, mask));

        // The handle does not keep the document alive. A view whose window has gone is entitled to
        // outlive it for as long as it takes to drop, and a deregistration that resurrected the
        // document in order to run would be the bug this avoids.
        let observations = self.observations_shared();
        let document = self.document_weak();
        ObservationHandle::new(move || {
            let Some(mask) = observations.borrow_mut().remove(node, what, registration) else {
                return;
            };
            let Some(document) = document.upgrade() else {
                return;
            };
            let document = document.borrow();
            let Some(index) =
                crate::id::to_document(node).and_then(|key| document.store().index_of(key))
            else {
                return;
            };
            // The filter is not consulted: recording what is watched takes no snapshot and marks
            // nothing, because what a view observes is not something any selector can see.
            let _ = document.edit(&zgui_dom::EverythingMatters, |edit| {
                edit.set_observed(index, mask);
            });
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use zgui_dom::Document;
    use zgui_interned::{AttrName, ClassName, ElementName};
    use zgui_view::Dom;
    use zgui_vocab::UiState;

    /// The attribute writes a hook heard, as name and new value.
    type Heard = Rc<RefCell<Vec<(String, Option<String>)>>>;

    use crate::dom::DocumentDom;

    /// A backend over a fresh document, holding a handle whose node has already been dropped.
    fn stale_row() -> (DocumentDom, zgui_view::NodeId) {
        let document = Rc::new(RefCell::new(Document::new()));
        let dom = DocumentDom::new(Rc::clone(&document));
        let row = dom.create_element(ElementName::new("row"));
        dom.insert(dom.root(row), row, None);
        dom.detach(row);
        // The record survives to the end of the frame; past it, the handle names nothing.
        dom.end_frame();
        (dom, row)
    }

    #[test]
    fn a_write_to_a_node_that_is_gone_updates_nothing_and_poisons_nothing() {
        // The shape of a stale binding: its element left with a closing overlay, and the effect
        // that writes it fires once more before its own scope is disposed of. The write has to be
        // nothing at all — a panic here unwinds through the open edit batch, poisons the document,
        // and every later change panics in its place.
        let (dom, row) = stale_row();

        // Qualified calls, because the mutation ledger reads the dotted spelling as a write
        // around the batch: these go through the seam, which batches inside, and the spelling
        // says so.
        Dom::set_attribute(&dom, row, AttrName::new("data-state"), Some("open"));
        dom.toggle_class(row, ClassName::new("lit"), true);
        Dom::set_classes(&dom, row, &[ClassName::new("lit")]);
        dom.set_ui_state(row, UiState::DISABLED, true);
        dom.set_text(row, "still here?");
        // Removing what is already gone is the same late echo, from a teardown's side.
        dom.detach(row);

        // Nothing unwound, so the document still takes changes.
        let next = dom.create_element(ElementName::new("row"));
        dom.insert(dom.root(next), next, None);
        assert_eq!(dom.parent(next), Some(dom.root(next)));
    }

    #[test]
    fn a_text_node_compares_its_text_without_a_batch() {
        let document = Rc::new(RefCell::new(Document::new()));
        let dom = DocumentDom::new(Rc::clone(&document));
        let empty = dom.create_text("");
        let text = dom.create_text("12");
        let revision = dom.revision();

        assert!(dom.text_is(empty, ""), "an absent text reads as empty");
        assert!(dom.text_is(text, "12"));
        assert!(!dom.text_is(text, "1"));
        assert_eq!(dom.revision(), revision, "a comparison opens no batch");

        let (stale, row) = stale_row();
        assert!(!stale.text_is(row, ""), "a node that is gone holds nothing");
    }

    #[test]
    fn a_replaced_tag_is_born_replaced_and_its_attributes_are_heard() {
        // The two halves of the substrate outside content stands on: an `image` element carries
        // the replaced flag from creation — before any content exists for it — and a write to its
        // attributes reaches the installed hook, with the value, after the write has landed.
        let document = Rc::new(RefCell::new(Document::new()));
        let dom = DocumentDom::new(Rc::clone(&document));

        let heard: Heard = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&heard);
        dom.set_attribute_hook(Rc::new(move |_node, name, value| {
            sink.borrow_mut()
                .push((name.as_str().to_owned(), value.map(str::to_owned)));
        }));

        let image = dom.create_element(ElementName::new("image"));
        let row = dom.create_element(ElementName::new("row"));
        dom.insert(dom.root(image), image, None);

        {
            let document = document.borrow();
            let index = dom.index_of(image);
            assert!(
                document
                    .store()
                    .core(index)
                    .flags()
                    .contains(zgui_dom::node::flags::NodeFlags::IS_REPLACED),
                "an image is replaced from the moment it exists"
            );
            let row = dom.index_of(row);
            assert!(
                !document
                    .store()
                    .core(row)
                    .flags()
                    .contains(zgui_dom::node::flags::NodeFlags::IS_REPLACED),
                "a row is not"
            );
        }

        Dom::set_attribute(&dom, image, AttrName::new("src"), Some("photo.png"));
        Dom::set_attribute(&dom, row, AttrName::new("src"), Some("ignored.png"));
        Dom::set_attribute(&dom, image, AttrName::new("src"), None);

        assert_eq!(
            heard.borrow().as_slice(),
            &[
                ("src".to_owned(), Some("photo.png".to_owned())),
                ("src".to_owned(), None),
            ],
            "the hook hears replaced elements only, removals included"
        );
    }

    #[test]
    fn a_watched_tag_is_heard_and_stays_out_of_the_replaced_names() {
        let document = Rc::new(RefCell::new(Document::new()));
        let dom = DocumentDom::new(Rc::clone(&document));
        dom.watch_attributes_of(ElementName::new("field"));

        let heard: Heard = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&heard);
        dom.set_attribute_hook(Rc::new(move |_node, name, value| {
            sink.borrow_mut()
                .push((name.as_str().to_owned(), value.map(str::to_owned)));
        }));

        let field = dom.create_element(ElementName::new("field"));
        let editor = dom.create_element(ElementName::new("editor"));
        dom.insert(dom.root(field), field, None);
        assert!(
            !document
                .borrow()
                .store()
                .core(dom.index_of(field))
                .flags()
                .contains(zgui_dom::node::flags::NodeFlags::IS_REPLACED),
            "a watched name keeps its content in the document"
        );

        Dom::set_attribute(&dom, field, AttrName::new("secure"), Some(""));
        Dom::set_attribute(&dom, editor, AttrName::new("secure"), Some(""));
        Dom::set_attribute(&dom, field, AttrName::new("secure"), None);

        assert_eq!(
            heard.borrow().as_slice(),
            &[
                ("secure".to_owned(), Some(String::new())),
                ("secure".to_owned(), None),
            ],
        );
    }

    #[test]
    fn a_teardown_on_a_poisoned_document_changes_nothing_and_panics_nowhere() {
        // A batch that panicked poisons the document. The scopes it leaves behind still take their
        // views down on the way out, and a second panic from a cleanup would abort the process.
        let document = Rc::new(RefCell::new(Document::new()));
        let dom = DocumentDom::new(Rc::clone(&document));
        let row = dom.create_element(ElementName::new("row"));
        dom.insert(dom.root(row), row, None);
        let listener = dom.add_listener(
            row,
            zgui_vocab::EventKind::Click,
            zgui_view::ListenerOptions::DEFAULT,
            Rc::new(|_| {}),
        );
        assert_eq!(dom.handler_count(), 1);

        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = document
                .borrow()
                .edit(&zgui_dom::EverythingMatters, |_| panic!("a batch panics"));
        }));
        assert!(unwound.is_err());
        assert!(document.borrow().is_poisoned());

        dom.remove_listener(row, listener);
        dom.detach(row);
        assert_eq!(
            dom.handler_count(),
            0,
            "the handler is released all the same"
        );
    }

    #[test]
    fn the_id_and_class_attributes_are_written_where_selectors_read_them() {
        let document = Rc::new(RefCell::new(Document::new()));
        let dom = DocumentDom::new(Rc::clone(&document));
        let row = dom.create_element(ElementName::new("row"));
        dom.insert(dom.root(row), row, None);

        let id_of = || {
            let doc = document.borrow();
            let store = doc.store();
            store
                .core(dom.index_of(row))
                .id_attr()
                .and_then(|ident| store.idents().resolve(ident))
                .map(|atom| atom.to_string())
        };
        let classes_of = || {
            let doc = document.borrow();
            doc.store()
                .classes_of(dom.index_of(row))
                .iter()
                .map(|class| class.to_string())
                .collect::<Vec<_>>()
        };

        assert_eq!(id_of(), None);
        Dom::set_attribute(&dom, row, AttrName::new("id"), Some("hero"));
        assert_eq!(id_of().as_deref(), Some("hero"));
        assert_eq!(
            dom.attribute(row, AttrName::new("id")).as_deref(),
            Some("hero")
        );
        Dom::set_attribute(&dom, row, AttrName::new("id"), Some(""));
        assert_eq!(id_of(), None, "an empty id names nothing");
        Dom::set_attribute(&dom, row, AttrName::new("id"), Some("next"));
        Dom::set_attribute(&dom, row, AttrName::new("id"), None);
        assert_eq!(id_of(), None);

        Dom::set_attribute(&dom, row, AttrName::new("class"), Some(" lit  wide "));
        assert_eq!(classes_of(), ["lit", "wide"]);
        assert_eq!(
            dom.attribute(row, AttrName::new("class")).as_deref(),
            Some("lit wide")
        );
        Dom::set_attribute(&dom, row, AttrName::new("class"), None);
        assert!(classes_of().is_empty());
    }
}
