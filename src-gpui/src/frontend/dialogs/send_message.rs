//! The message sent to a session (`ModalKind::SendMessage`), as Task
//! Manager's "Send message" dialog: a title, the message, and whether the
//! session's user may answer "Cancel" beside "OK". The answer is reported
//! once it comes (`users.rs`).
use super::super::*;
use super::run_task::checkbox_box;
use super::{Modal, ModalKind};
use gpui_kit::component::dialog::Dialog;
use widgets::{Field, ToastKind, Tone};

impl Desktop {
    /// The dialog's text boxes: the title, starting as Task Manager's own
    /// message title, and the message. Enter in either reaches the dialog's
    /// own Enter (`confirm_dialog`), which sends.
    pub(super) fn init_message_forms(
        &mut self,
        args: &mut Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if args.get("cancellable").is_none() {
            args["cancellable"] = json!(true);
        }
        self.form(
            "messageTitle",
            &label("processes.user.message.titleValue"),
            window,
            cx,
        );
        self.form("messageBody", "", window, cx);
    }

    /// The open `sendMessage` dialog, if it is the one on top.
    fn message_modal_mut(&mut self) -> Option<&mut Modal> {
        self.overlay
            .modal
            .as_mut()
            .filter(|modal| modal.kind == ModalKind::SendMessage)
    }

    /// Sends the message the open dialog holds; an empty one keeps the dialog
    /// and says so. A fixture never sends it; a test control (`resolve`)
    /// answers in its place.
    pub(super) fn send_message_from_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(args) = self.message_modal_mut().map(|modal| modal.args.clone()) else {
            return;
        };
        let (Some(title), Some(body)) = (
            self.form_value("messageTitle", cx),
            self.form_value("messageBody", cx),
        ) else {
            return;
        };
        if body.is_empty() {
            self.notify_toast(ToastKind::Error, label("processes.user.message.empty"));
            return;
        }
        self.overlay.forms.remove("messageTitle");
        self.overlay.forms.remove("messageBody");
        self.close_overlay(window, cx);
        self.request(
            crate::app_command::AppCommand::SendSessionMessage {
                session: args["session"].as_u64().unwrap_or(0) as u32,
                title,
                message: body,
                cancellable: boolean(&args, "cancellable"),
            },
            None,
            crate::app_command::RequestMeta {
                target_name: Some(text(&args, "name").to_owned()),
                ..Default::default()
            },
            window,
            cx,
        );
    }

    /// The value of a dialog's text box (`overlay.forms`), the whitespace at
    /// both ends removed; `None` without one.
    fn form_value(&self, key: &str, cx: &App) -> Option<String> {
        self.overlay
            .forms
            .get(key)
            .map(|input| input.read(cx).value().trim().to_owned())
    }

    /// The dialog: the session the message goes to, the title and the
    /// message, whether its user may cancel, then Send and Cancel.
    pub(super) fn send_message_dialog(
        &self,
        dialog: Dialog,
        modal: &Modal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let p = self.nav.palette;
        let id = modal.id;
        let cancellable = boolean(&modal.args, "cancellable");
        let field_label = |text: String| {
            div()
                .text_size(theme::font(12.))
                .font_weight(theme::LABEL_WEIGHT)
                .child(text)
        };
        let field = |key: &str, placeholder: String| {
            self.overlay.forms.get(key).map(|input| {
                self.text_field(
                    input,
                    widgets::input(input),
                    Field::Boxed,
                    placeholder.into(),
                    true,
                    window,
                    cx,
                )
            })
        };
        let title_field = field("messageTitle", String::new());
        let body_field = field(
            "messageBody",
            label("processes.user.message.bodyPlaceholder"),
        );
        dialog
            .child(
                self.dialog_body(id).child(
                    div()
                        .pt(px(22.))
                        .px(px(24.))
                        .pb(px(20.))
                        .flex()
                        .flex_col()
                        .child(self.dialog_title(modal.title.clone()))
                        .child(
                            div()
                                .mt(px(6.))
                                .mb(px(16.))
                                .truncate()
                                .text_size(theme::font(13.))
                                .text_color(p.muted)
                                .child(modal.body.clone()),
                        )
                        .child(field_label(label("processes.user.message.titleLabel")))
                        .when_some(title_field, |d, field| {
                            d.child(div().mt(px(6.)).child(field))
                        })
                        .child(field_label(label("processes.user.message.bodyLabel")).mt(px(14.)))
                        .when_some(body_field, |d, field| {
                            d.child(div().mt(px(6.)).child(field))
                        })
                        .child(self.cancellable_row(id, cancellable, cx).mt(px(16.))),
                ),
            )
            .footer(
                self.measure(id, 1).child(
                    self.dialog_footer()
                        .child(
                            self.btn(
                                format!("modal-{id}-send"),
                                label("processes.user.message.send"),
                                None,
                                Tone::Accent,
                            )
                            .min_w(px(96.))
                            .track_focus(&self.primary_focus(id, cx))
                            .on_click(cx.listener(
                                |this, _, window, cx| this.send_message_from_dialog(window, cx),
                            )),
                        )
                        .child(
                            self.btn(
                                format!("modal-{id}-cancel"),
                                label("common.cancel"),
                                None,
                                Tone::Plain,
                            )
                            .min_w(px(96.))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                            ),
                        ),
                ),
            )
    }

    /// Whether the session's user may answer "Cancel": a check the click
    /// toggles, as the run dialog's checks do.
    fn cancellable_row(&self, id: u64, checked: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.nav.palette;
        div()
            .id(("message-cancellable", id))
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .child(layout::anchor_probe(
                "message-cancellable",
                self.nav.anchors.clone(),
            ))
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(modal) = this.message_modal_mut() {
                    let next = !boolean(&modal.args, "cancellable");
                    modal.args["cancellable"] = json!(next);
                }
                window.refresh();
                cx.notify();
            }))
            .child(checkbox_box(checked, p))
            .child(label("processes.user.message.cancellable"))
    }
}
