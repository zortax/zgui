//! A modal surface with another surface over it.
//!
//! A dialog opened while another one is open is drawn over it and takes the presses, whichever of
//! the two was written first. A settings dialog opened by a shortcut over a picture viewer is the
//! case: the settings dialog is written earlier in the page.
//!
//! A toast over a dialog takes a press without closing the dialog. When the toast goes, focus goes
//! back into the dialog, so its keys keep working.

mod desktop;

use std::cell::RefCell;
use std::rc::Rc;

use desktop::stage::Stage;
use zgui::prelude::*;
use zgui::reactive::LocalStorage;
use zgui_ui::prelude::*;
use zgui_ui_tokens::prelude::*;

/// The signals the view built: whether each dialog is open, and how often the first one's button
/// was pressed.
type Built = Rc<
    RefCell<
        Option<(
            RwSignal<bool, LocalStorage>,
            RwSignal<bool, LocalStorage>,
            RwSignal<u32, LocalStorage>,
        )>,
    >,
>;

#[test]
fn a_dialog_opened_over_another_is_drawn_over_it_and_takes_its_presses() {
    let built: Built = Rc::default();
    let handed = Rc::clone(&built);
    let mut stage = Stage::open(".page { padding: 24px }", move || {
        let first = RwSignal::new_local(false);
        let second = RwSignal::new_local(false);
        let pressed = RwSignal::new_local(0_u32);
        *handed.borrow_mut() = Some((first, second, pressed));
        view! { ThemeProvider { column(class = "page") {
            Dialog(open = first) {
                DialogContent {
                    DialogTitle {"Settings"}
                    Button(on:click = move |_| pressed.update(|count| *count += 1)) {"Apply"}
                }
            }
            Dialog(open = second) {
                DialogContent {DialogTitle {"Picture"}}
            }
        } } }
    });
    let (first, second, pressed) = built.borrow().expect("the view was built");

    second.set(true);
    stage.settle();
    first.set(true);
    stage.settle();

    stage.click_saying("Apply");
    stage.settle();
    assert_eq!(
        pressed.get_untracked(),
        1,
        "the press did not reach the dialog opened last"
    );
    assert!(
        first.get_untracked(),
        "the press closed the dialog opened last"
    );
    assert!(second.get_untracked());

    stage.key(NamedKey::Escape);
    stage.settle();
    assert!(
        !first.get_untracked(),
        "Escape did not close the dialog opened last"
    );
    assert!(
        second.get_untracked(),
        "Escape closed the dialog under it too"
    );
}

/// Pushes a toast with an "Open" action that counts its runs into `ran`.
#[component]
fn Announce(ran: RwSignal<u32, LocalStorage>) -> impl IntoView {
    if let Some(toasts) = zgui_ui::toast::use_toaster() {
        toasts.push(
            zgui_ui::toast::Toast::new("Saved")
                .persistent()
                .action("Open", move || ran.update(|count| *count += 1)),
        );
    }
    ""
}

#[test]
fn focus_returns_to_the_dialog_after_a_press_on_a_toast_over_it() {
    type Signals = Rc<RefCell<Option<(RwSignal<bool, LocalStorage>, RwSignal<u32, LocalStorage>)>>>;
    let built: Signals = Rc::default();
    let handed = Rc::clone(&built);
    let mut stage = Stage::open(".page { padding: 24px }", move || {
        let open = RwSignal::new_local(true);
        let ran = RwSignal::new_local(0_u32);
        *handed.borrow_mut() = Some((open, ran));
        view! { ThemeProvider { Toaster { column(class = "page") {
            Dialog(open = open) {
                DialogContent {
                    DialogTitle {"Picture"}
                    Button {"Save"}
                }
            }
            Announce(ran = ran)
        } } } }
    });
    let (open, ran) = built.borrow().expect("the view was built");
    stage.settle();

    stage.click_saying("Open");
    // The toast plays its exit animation and goes.
    stage.hold(std::time::Duration::from_millis(600));
    assert_eq!(ran.get_untracked(), 1, "the toast's action did not run");
    assert!(
        open.get_untracked(),
        "the press on the toast closed the dialog"
    );
    assert_eq!(
        stage.focused_text(),
        "Save",
        "focus did not return to the dialog when the toast went"
    );

    stage.key(NamedKey::Escape);
    stage.settle();
    assert!(!open.get_untracked(), "Escape did not reach the dialog");
}

/// A picture viewer that a room view mounts, rebuilt for each room.
#[component]
fn Viewer(open: RwSignal<bool, LocalStorage>) -> impl IntoView {
    view! {
        Dialog(open = open) {
            DialogContent {DialogTitle {"Picture"}}
        }
    }
}

#[test]
fn a_dialog_opened_over_one_from_a_rebuilt_view_is_drawn_over_it() {
    let built: Built = Rc::default();
    let handed = Rc::clone(&built);
    let room = Rc::new(RefCell::new(None::<RwSignal<u32, LocalStorage>>));
    let room_handed = Rc::clone(&room);
    let mut stage = Stage::open(".page { padding: 24px }", move || {
        let first = RwSignal::new_local(false);
        let second = RwSignal::new_local(false);
        let pressed = RwSignal::new_local(0_u32);
        let shown = RwSignal::new_local(0_u32);
        *handed.borrow_mut() = Some((first, second, pressed));
        *room_handed.borrow_mut() = Some(shown);
        view! { ThemeProvider { column(class = "page") {
            Dialog(open = first) {
                DialogContent {
                    DialogTitle {"Settings"}
                    Button(on:click = move |_| pressed.update(|count| *count += 1)) {"Apply"}
                }
            }
            {move || {
                shown.track();
                view! { Viewer(open = second) }
            }}
        } } }
    });
    let (first, second, pressed) = built.borrow().expect("the view was built");
    let shown = room.borrow().expect("the view was built");
    shown.set(1);
    stage.settle();

    second.set(true);
    stage.settle();
    first.set(true);
    stage.settle();

    stage.click_saying("Apply");
    stage.settle();
    assert_eq!(
        pressed.get_untracked(),
        1,
        "the press did not reach the dialog opened last"
    );
    assert!(first.get_untracked());
}
