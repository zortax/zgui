//! A portal aimed at an element of the page: its content goes under that element, keeps the
//! scope it was written in, and stays where it was written while the element is not built. It
//! follows the handle as the element is built and dropped.

use std::rc::Rc;

use zgui_interned::ElementName;
use zgui_reactive::{Mounted, flush, install};
use zgui_view::stub::{StubDom, StubHost};
use zgui_view::{
    Anchor, AnyView, BuildCxOwned, DocumentId, DomHandle, HostHandle, NodeRef, Portal, View,
};

struct Page {
    backend: Rc<StubDom>,
    dom: DomHandle,
    host: HostHandle,
    window: Mounted,
    cx: BuildCxOwned,
    root: zgui_view::NodeId,
}

fn page() -> Page {
    install().ok();
    let backend = Rc::new(StubDom::new(DocumentId::FIRST));
    let dom = DomHandle::from_rc(backend.clone());
    let host = HostHandle::new(StubHost::default());
    let window = Mounted::new();
    let cx = BuildCxOwned::new(
        dom.clone(),
        host.clone(),
        window.owner().clone(),
        DocumentId::FIRST,
    );
    let root = dom.create_element(ElementName::new("root"));
    Page {
        backend,
        dom,
        host,
        window,
        cx,
        root,
    }
}

#[test]
fn the_content_goes_under_the_named_element_after_its_children() {
    let p = page();
    let bar = p.dom.create_element(ElementName::new("bar"));
    p.dom.insert(p.root, bar, None);
    let own = p.dom.create_text("keys ");
    p.dom.insert(bar, own, None);
    let panel = p.dom.create_element(ElementName::new("panel"));
    p.dom.insert(p.root, panel, None);
    let head = p.window.with(NodeRef::new);
    head.bind(bar, &p.dom, &p.host);

    let mut state = p.window.with(|| {
        Portal::new(|| AnyView::new("title"))
            .into_node(head)
            .build(&mut p.cx.cx())
    });
    state.mount(&p.dom, panel, None);

    assert_eq!(p.backend.text_content(bar), "keys title");
    assert_eq!(
        p.backend.text_content(panel),
        "",
        "only the marker stays in the panel"
    );

    state.unmount(&p.dom);
    assert_eq!(p.backend.text_content(bar), "keys ");
    p.window.unmount();
}

#[test]
fn an_unbound_target_leaves_the_content_where_it_was_written() {
    let p = page();
    let after = p.dom.create_text("]");
    p.dom.insert(p.root, after, None);
    let head = p.window.with(NodeRef::new);

    let mut state = p.window.with(|| {
        Portal::new(|| AnyView::new("title"))
            .into_node(head)
            .build(&mut p.cx.cx())
    });
    state.mount(&p.dom, p.root, Some(after));

    assert_eq!(p.backend.text_content(p.root), "title]");
    state.unmount(&p.dom);
    assert_eq!(p.backend.text_content(p.root), "]");
    p.window.unmount();
}

#[test]
fn the_content_follows_a_target_built_after_the_portal_and_comes_back_when_it_goes() {
    let p = page();
    let after = p.dom.create_text("]");
    p.dom.insert(p.root, after, None);
    let bar = p.dom.create_element(ElementName::new("bar"));
    p.dom.insert(p.root, bar, None);
    let head = p.window.with(NodeRef::new);

    let mut state = p.window.with(|| {
        Portal::new(|| AnyView::new("title"))
            .into_node(head)
            .build(&mut p.cx.cx())
    });
    state.mount(&p.dom, p.root, Some(after));
    assert_eq!(p.backend.text_content(p.root), "title]");

    head.bind(bar, &p.dom, &p.host);
    flush();
    assert_eq!(
        p.backend.text_content(bar),
        "title",
        "the content moves under the new target"
    );
    assert_eq!(p.backend.text_content(p.root), "]title");

    head.release(bar);
    flush();
    assert_eq!(
        p.backend.text_content(bar),
        "",
        "a dropped target gives the content back"
    );
    assert_eq!(
        p.backend.text_content(p.root),
        "title]",
        "the content is back where the portal is written"
    );

    state.unmount(&p.dom);
    assert_eq!(p.backend.text_content(p.root), "]");
    p.window.unmount();
}
