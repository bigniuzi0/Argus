//! Connecting another account's session (`ModalKind::Connect`), as Task
//! Manager asks for that account's password first: the session manager
//! takes no password for the caller's own account only (`users.rs` sends
//! that at once). A wrong password keeps the dialog with the reason in it.
use super::super::*;
use super::{Modal, ModalKind};
use gpui_kit::component::dialog::Dialog;
use widgets::{Field, Tone};

/// The dialog's text box (`overlay.forms`) and the busy mark its request
/// holds (`overlay.busy`).
const FORM: &str = "connectPassword";
const BUSY: &str = "connect";

impl Desktop {
    /// The dialog's text box: the account's password, masked.
    pub(super) fn init_connect_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.forms.insert(
            FORM.into(),
            cx.new(|cx| {
                let mut state = InputState::new(window, cx);
                state.set_masked(true, window, cx);
                state
            }),
        );
    }

    /// The open `connect` dialog, if it is the one on top.
    fn connect_modal_mut(&mut self) -> Option<&mut Modal> {
        self.overlay
            .modal
            .as_mut()
            .filter(|modal| modal.kind == ModalKind::Connect)
    }

    fn connect_modal(&self) -> Option<&Modal> {
        self.overlay
            .modal
            .as_ref()
            .filter(|modal| modal.kind == ModalKind::Connect)
    }

    /// Connects the session of the open dialog with the password typed in
    /// it; the dialog stays until the answer (`connect_succeeded`,
    /// `connect_failed`). A fixture never asks the host; a test control
    /// (`resolve`) answers in its place.
    pub(super) fn connect_from_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(args) = self.connect_modal_mut().map(|modal| modal.args.clone()) else {
            return;
        };
        if self.overlay.busy.contains(BUSY) {
            return;
        }
        let password = self
            .overlay
            .forms
            .get(FORM)
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        self.overlay.busy.insert(BUSY.into());
        if let Some(modal) = self.connect_modal_mut() {
            modal.error = None;
        }
        self.request(
            crate::app_command::AppCommand::ConnectSession {
                session: args["session"].as_u64().unwrap_or(0) as u32,
                password,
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

    /// Whether the dialog asking for the password is open.
    pub(in crate::frontend) fn connecting_in_dialog(&self) -> bool {
        self.connect_modal().is_some()
    }

    /// The dialog once the password went through: it closes, the notice
    /// follows (`session_action_notice`).
    pub(in crate::frontend) fn connect_succeeded(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlay.busy.remove(BUSY);
        if self.connect_modal().is_some() {
            self.close_overlay(window, cx);
        }
    }

    /// The dialog once the password was refused or the connection failed:
    /// the reason shows in it for another try, the password selected.
    pub(in crate::frontend) fn connect_failed(
        &mut self,
        error: &crate::app_command::HostActionError,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlay.busy.remove(BUSY);
        let Some(modal) = self.connect_modal_mut() else {
            return;
        };
        let name = text(&modal.args, "name").to_owned();
        let reason = match error.kind() {
            "accessDenied" => {
                argus_core::i18n::format("processes.user.connect.denied", &[("name", &name)])
            }
            "notFound" => {
                argus_core::i18n::format("processes.user.connect.gone", &[("name", &name)])
            }
            _ => argus_core::i18n::format(
                "processes.user.connect.failed",
                &[("name", &name), ("error", &message)],
            ),
        };
        modal.error = Some(reason);
        if let Some(input) = self.overlay.forms.get(FORM).cloned() {
            input.update(cx, |state, cx| {
                state.select_all(window, cx);
                state.focus(window, cx);
            });
        }
    }

    /// The dialog: the session to connect to, its account's password, the
    /// reason of a refused one, then Connect and Cancel.
    pub(super) fn connect_dialog(
        &self,
        dialog: Dialog,
        modal: &Modal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let p = self.nav.palette;
        let id = modal.id;
        let field = self.overlay.forms.get(FORM).map(|input| {
            self.text_field(
                input,
                widgets::input(input),
                Field::Boxed,
                label("processes.user.connect.passwordPlaceholder").into(),
                true,
                window,
                cx,
            )
        });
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
                                .text_size(theme::font(13.))
                                .text_color(p.muted)
                                .child(modal.body.clone()),
                        )
                        .child(
                            div()
                                .text_size(theme::font(12.))
                                .font_weight(theme::LABEL_WEIGHT)
                                .child(label("processes.user.connect.passwordLabel")),
                        )
                        .when_some(field, |d, field| d.child(div().mt(px(6.)).child(field)))
                        .when_some(modal.error.clone(), |d, error| {
                            d.child(
                                div()
                                    .mt(px(10.))
                                    .text_size(theme::font(12.))
                                    .text_color(p.danger)
                                    .child(error),
                            )
                        }),
                ),
            )
            .footer(
                self.measure(id, 1).child(
                    self.dialog_footer()
                        .child(
                            self.btn(
                                format!("modal-{id}-connect"),
                                label("processes.user.connect.action"),
                                None,
                                Tone::Accent,
                            )
                            .min_w(px(96.))
                            .track_focus(&self.primary_focus(id, cx))
                            .on_click(cx.listener(
                                |this, _, window, cx| this.connect_from_dialog(window, cx),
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

    /// Drops what the dialog kept (`after_close`).
    pub(super) fn forget_connect_dialog(&mut self) {
        self.overlay.forms.remove(FORM);
        self.overlay.busy.remove(BUSY);
    }
}
