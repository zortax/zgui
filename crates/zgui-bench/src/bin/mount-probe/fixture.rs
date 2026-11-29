//! The document the probe mounts: an overview page with an orders table, and a messages page.
//!
//! The rows hold no reactive hole, handler or signal. Each value is a string built at mount, so a
//! frame that builds a row measures element construction alone.

use std::rc::Rc;

use zgui::prelude::*;
use zgui::reactive::LocalStorage;
use zgui_ui::prelude::*;
use zgui_ui_tokens::prelude::*;

/// The sheet of the document.
pub(crate) const SHEET: &str = zgui::css!(
    ":root { background-color: #f3f4f6; font-family: sans-serif; font-size: 14px; color: #111827 }
     .content { width: 100%; height: 100% }
     .content__body { padding: 24px 9px 24px 24px; gap: 16px }
     .card {
        flex-shrink: 0;
        border-radius: 12px;
        background-color: #ffffff;
        box-shadow: 0 4px 12px rgba(17, 24, 39, 0.1);
     }
     .filters { width: 336px; padding: 20px }
     .check { height: 32px; gap: 10px; align-items: center }
     .compare { height: 40px; align-items: center; justify-content: space-between }
     .actions { gap: 12px; justify-content: flex-end }
     .orders { overflow: hidden }
     .order {
        flex-shrink: 0;
        height: 52px;
        padding: 0 24px;
        align-items: center;
        border-bottom: 1px solid #f3f4f6;
        background-color: #ffffff;
     }
     .order:hover { background-color: #eef2ff }
     .col { flex-shrink: 0; align-items: center }
     .col-order { width: 116px }
     .order .col-order { color: #6b7280 }
     .col-customer { width: 300px; gap: 12px }
     .col-status { width: 160px }
     .col-progress { width: 120px }
     .col-amount { flex: 1; flex-shrink: 1; min-width: 0; justify-content: flex-end }
     .order .col-amount { font-weight: 600 }
     .avatar {
        flex-shrink: 0;
        width: 28px;
        height: 28px;
        border-radius: 14px;
        align-items: center;
        justify-content: center;
        color: #ffffff;
        font-size: 11px;
        font-weight: 600;
     }
     .pill {
        height: 22px;
        padding: 0 10px;
        border-radius: 11px;
        align-items: center;
        font-size: 12px;
        font-weight: 600;
     }
     .pill.paid { background-color: #dcfce7; color: #166534 }
     .pill.refunded { background-color: #fee2e2; color: #991b1b }
     .pill.shipped { background-color: #dbeafe; color: #1e40af }
     .pill.pending { background-color: #fef3c7; color: #92400e }
     .progress { width: 120px; height: 6px; border-radius: 3px; background-color: #e5e7eb }
     .progress__fill { height: 100%; border-radius: 3px; background-color: #4f46e5 }
     .feed { gap: 12px }
     .message { padding: 16px 20px; gap: 12px }
     .message__avatar {
        flex-shrink: 0;
        width: 36px;
        height: 36px;
        border-radius: 18px;
        align-items: center;
        justify-content: center;
        color: #ffffff;
        font-size: 13px;
        font-weight: 600;
     }
     .message__text { flex: 1; min-width: 0 }
     .message__head { gap: 8px; align-items: baseline; line-height: 20px }
     .message__author { font-weight: 600 }
     .message__time { font-size: 13px; color: #6b7280 }
     .message__body { line-height: 20px }"
);

/// The first names of the customers and authors.
const FIRST_NAMES: [&str; 8] = [
    "Olivia", "Lucas", "Hanna", "Elias", "Clara", "Felix", "Noah", "Mia",
];

/// The last names of the customers and authors.
const LAST_NAMES: [&str; 8] = [
    "Schmidt", "Kowalski", "Larsen", "Okafor", "Moreau", "Rossi", "Novak", "Petrov",
];

/// The avatar colors.
const AVATARS: [u32; 6] = [
    0xf8_71_71, 0x60_a5_fa, 0xfb_bf_24, 0xf4_72_b6, 0x34_d3_99, 0xa7_8b_fa,
];

/// The sentences a message body takes one to three of.
const SENTENCES: [&str; 5] = [
    "The export for last quarter is ready and I attached the summary to the ticket.",
    "I moved the review to Thursday so that everyone from the warehouse team can join us.",
    "Conversion went down after the redesign of the checkout, so we are testing the old layout again.",
    "Refunds are up a little this week, mostly from one campaign that ran with the wrong price.",
    "Two orders are still waiting for the customs papers and should go out early next week.",
];

/// The page the scroll container shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    /// The filter card and the orders table.
    Overview,
    /// The message cards.
    Messages,
}

/// The signals the probe writes to change the document.
#[derive(Clone, Copy)]
pub(crate) struct Ctx {
    /// The page shown.
    pub(crate) page: RwSignal<Page, LocalStorage>,
    /// Whether the search hides each order.
    pub(crate) hidden: RwSignal<bool, LocalStorage>,
    /// Whether each of the four statuses is shown.
    pub(crate) shown: [RwSignal<Checked, LocalStorage>; 4],
    /// The value of the switch in the filter card.
    pub(crate) compare: RwSignal<bool, LocalStorage>,
}

impl Ctx {
    /// The state at startup: the overview, each order shown.
    pub(crate) fn new() -> Self {
        Self {
            page: RwSignal::new_local(Page::Overview),
            hidden: RwSignal::new_local(false),
            shown: std::array::from_fn(|_| RwSignal::new_local(Checked::Yes)),
            compare: RwSignal::new_local(false),
        }
    }
}

/// One order of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Order {
    /// The order number, which is also the key of the row.
    number: usize,
    /// The name of the customer.
    customer: String,
    /// The two initials of the customer.
    initials: String,
    /// The avatar color.
    avatar: u32,
    /// The status, an index of [`STATUSES`].
    status: usize,
    /// The progress in percent.
    progress: usize,
    /// The amount in cents.
    cents: usize,
}

/// The label and the pill classes of each status.
const STATUSES: [(&str, &str); 4] = [
    ("Paid", "pill paid"),
    ("Refunded", "pill refunded"),
    ("Shipped", "pill shipped"),
    ("Pending", "pill pending"),
];

/// Returns order `index`.
fn order(index: usize) -> Order {
    let first = FIRST_NAMES[(index * 7) % FIRST_NAMES.len()];
    let last = LAST_NAMES[(index * 5 + index / 3) % LAST_NAMES.len()];
    Order {
        number: 10_200 + index,
        customer: format!("{first} {last}"),
        initials: format!("{}{}", &first[..1], &last[..1]),
        avatar: AVATARS[(index * 5) % AVATARS.len()],
        status: index % 4,
        progress: (index * 37) % 101,
        cents: (index * 7919) % 500_000 + 1_000,
    }
}

/// Returns a color as CSS.
fn hex(color: u32) -> String {
    format!("#{color:06x}")
}

/// Returns the orders the table shows, and tracks the search and the status signals.
fn shown(orders: &[Order], ctx: Ctx) -> Vec<Order> {
    if ctx.hidden.get() {
        return Vec::new();
    }
    let statuses = ctx.shown.map(|shown| shown.get().is_checked());
    orders
        .iter()
        .filter(|order| statuses[order.status])
        .cloned()
        .collect()
}

/// One order: number, customer with avatar, status pill, progress bar and amount.
#[component]
fn OrderRow(order: Order) -> impl IntoView {
    let (label, pill) = STATUSES[order.status];
    view! {
        row(class = "order") {
            row(class = "col col-order") {{format!("#{}", order.number)}}
            row(class = "col col-customer") {
                row(class = "avatar", style:background-color = hex(order.avatar)) {{order.initials.clone()}}
                text(class = "customer") {{order.customer.clone()}}
            }
            row(class = "col col-status") {
                row(class = pill) {{label}}
            }
            row(class = "col col-progress") {
                box(class = "progress") {
                    box(class = "progress__fill", style:width = format!("{}%", order.progress))
                }
            }
            row(class = "col col-amount") {{format!("${}.{:02}", order.cents / 100, order.cents % 100)}}
        }
    }
}

/// The orders card: one keyed row per order that passes the filters.
#[component]
fn OrdersTable(count: usize, ctx: Ctx) -> impl IntoView {
    let orders: Rc<Vec<Order>> = Rc::new((0..count).map(order).collect());
    view! {
        column(class = "card orders") {
            for order in move || shown(&orders, ctx), key = |order: &Order| order.number {
                OrderRow(order = order)
            }
        }
    }
}

/// The checkbox and label of one status.
#[component]
fn StatusCheck(status: usize, ctx: Ctx) -> impl IntoView {
    let label = NodeRef::new();
    let check = NodeRef::new();
    view! {
        row(class = "check") {
            Checkbox(node_ref = check, checked = ctx.shown[status], labelled_by = label)
            Label(node_ref = label, control = check) {{STATUSES[status].0}}
        }
    }
}

/// The filter card: the part of the page that is made of library components.
#[component]
fn FilterCard(ctx: Ctx) -> impl IntoView {
    let compare_label = NodeRef::new();
    let compare_switch = NodeRef::new();
    view! {
        column(class = "card filters") {
            text() {"Filters"}
            column() {
                {Vec::from(std::array::from_fn::<_, 4, _>(|status| view! {
                    StatusCheck(status = status, ctx = ctx)
                }.into_view()))}
            }
            row(class = "compare") {
                Label(node_ref = compare_label, control = compare_switch) {"Compare to previous period"}
                Switch(node_ref = compare_switch, checked = ctx.compare, labelled_by = compare_label)
            }
            row(class = "actions") {
                Button(variant = ButtonVariant::Outline) {"Reset"}
                Button() {"Apply"}
            }
        }
    }
}

/// One message: the avatar, the author and the time on one line, and the body below.
#[component]
fn MessageCard(index: usize) -> impl IntoView {
    let first = FIRST_NAMES[(index * 3 + 1) % FIRST_NAMES.len()];
    let last = LAST_NAMES[(index * 7 + 2) % LAST_NAMES.len()];
    let body = (0..=index % 3)
        .map(|k| SENTENCES[(index * 5 + k * 7) % SENTENCES.len()])
        .collect::<Vec<_>>()
        .join(" ");
    view! {
        row(class = "card message") {
            row(class = "message__avatar", style:background-color = hex(AVATARS[(index * 3) % AVATARS.len()])) {
                {format!("{}{}", &first[..1], &last[..1])}
            }
            column(class = "message__text") {
                row(class = "message__head") {
                    text(class = "message__author") {{format!("{first} {last}")}}
                    text(class = "message__time") {{format!("{:02}:{:02}", 8 + index / 60 % 12, index * 7 % 60)}}
                }
                text(class = "message__body") {{body}}
            }
        }
    }
}

/// The feed of `count` message cards.
#[component]
fn MessageFeed(count: usize) -> impl IntoView {
    view! {
        column(class = "content__body feed") {
            {(0..count)
                .map(|index| view! { MessageCard(index = index) }.into_view())
                .collect::<Vec<_>>()}
        }
    }
}

/// The document: one scroll container with the page `ctx.page` names.
#[component]
pub(crate) fn Root(count: usize, ctx: Ctx) -> impl IntoView {
    view! {
        ThemeProvider(light = Theme::light(), scheme = ColorScheme::Light) {
            scroll(class = "content") {
                if move || ctx.page.get() == Page::Overview {
                    column(class = "content__body") {
                        FilterCard(ctx = ctx)
                        OrdersTable(count = count, ctx = ctx)
                    }
                } else {
                    MessageFeed(count = count)
                }
            }
        }
    }
}
