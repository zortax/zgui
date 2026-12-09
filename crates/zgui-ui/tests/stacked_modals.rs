//! A modal surface with another surface over it.
//!
//! A dialog opened while another one is open is drawn over it and takes the presses, whichever of
//! the two was written first. A settings dialog opened by a shortcut over a picture viewer is the
//! case: the settings dialog is written earlier in the page.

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
