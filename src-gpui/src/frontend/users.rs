//! Grouping the process list by user: the preference, its setting, and the
//! groups the rows are built from (`model::UserGroups`).
use super::*;
use model::{UserGrouping, UserGroups};
use widgets::ToastKind;

impl Desktop {
    /// The saved `groupByUser` choice; automatic until one is saved.
    pub(in crate::frontend) fn user_grouping(&self) -> UserGrouping {
        UserGrouping::parse(&self.prefs.get(model::USER_GROUPING, Value::Null))
    }

    /// The users the process list is grouped by, if the choice groups it for
    /// the users signed in now.
    pub(in crate::frontend) fn user_groups(&self) -> Option<UserGroups> {
        let sessions = self.snapshot.as_ref().map_or(&[][..], |s| &s.sessions);
        UserGroups::grouping(sessions, self.user_grouping())
    }

    /// The key of the row that stands for a process's app in the apps view.
    pub(in crate::frontend) fn app_row_key(&self, process: &argus_core::ProcessRow) -> String {
        let processes = self.snapshot.as_ref().map_or(&[][..], |s| &s.processes);
        let key = model::app_key(processes, process);
        match self.user_groups() {
            Some(users) => model::scoped_key(&key, users.id_of(process)),
            None => key,
        }
    }

    /// Folds or unfolds a user's group and keeps the choice.
    pub(in crate::frontend) fn fold_user(&mut self, group: &str, folded: bool) {
        let changed = if folded {
            self.process.user_folds.insert(group.to_owned())
        } else {
            self.process.user_folds.remove(group)
        };
        if changed {
            let mut folds = self.process.user_folds.iter().collect::<Vec<_>>();
            folds.sort();
            self.prefs.set(model::USER_FOLDS, folds);
        }
    }

    /// What a session's heading offers below folding, as the Users page of
    /// Task Manager does: connecting a session that is signed in with no
    /// display or client attached, disconnecting one that has either,
    /// signing its user out (asked about first), sending it a message, and
    /// Control Panel's User Accounts. Nothing for the system's group.
    pub(in crate::frontend) fn user_menu(&self, row: &Row) -> Vec<MenuItem> {
        let Some(heading) = row.user.filter(|heading| !heading.system) else {
            return Vec::new();
        };
        let Some(users) = self.user_groups() else {
            return Vec::new();
        };
        let sessions = users.sessions_of(row.key.strip_prefix("u:").unwrap_or(&row.key));
        // The session behind the group names its account.
        let Some(snapshot) = self.snapshot.as_ref() else {
            return Vec::new();
        };
        let Some(session) = snapshot
            .sessions
            .iter()
            .find(|session| sessions.contains(&session.id))
        else {
            return Vec::new();
        };
        // Windows lets a user act on their own sessions, the interface's and
        // the other ones of their account; another account's session takes
        // administrator rights, which only an elevated Argus has.
        let own = snapshot.sessions.iter().find(|session| session.current);
        let same_account = own.is_some_and(|own| own.same_account(session));
        let allowed = heading.current || same_account || self.held.info.elevated;
        // A danger entry keeps its colour when disabled: left plain when
        // unavailable, beside the reason.
        let needs_admin = label("processes.user.needsAdmin");
        // The session manager takes no password for the caller's own
        // account; another account's session asks for it first, as Task
        // Manager does (`connect.rs`).
        let connect_to = if same_account {
            FrontendAction::Invoke(crate::app_command::UiCommand::ConnectSession {
                session: session.id,
                name: row.title.clone(),
            })
        } else {
            FrontendAction::Dialog(
                "connect".into(),
                json!({
                    "name": row.title,
                    "session": session.id,
                    "user": session.user,
                }),
            )
        };
        let connect = MenuItem::new(label("processes.user.connect.action"), connect_to)
            .icon("ConnectIcon")
            .disabled(!allowed || !heading.connectable());
        let connect = if allowed {
            connect
        } else {
            connect.detail(needs_admin.clone())
        };
        let disconnect = MenuItem::new(
            label("processes.user.disconnect.action"),
            FrontendAction::Invoke(crate::app_command::UiCommand::DisconnectSession {
                session: session.id,
                name: row.title.clone(),
            }),
        )
        .icon("DisconnectIcon")
        .disabled(!allowed || !heading.disconnectable());
        let disconnect = if allowed {
            disconnect
        } else {
            disconnect.detail(needs_admin.clone())
        };
        let message = MenuItem::new(
            label("processes.user.message.action"),
            FrontendAction::Dialog(
                "sendMessage".into(),
                json!({
                    "name": row.title,
                    "session": session.id,
                }),
            ),
        )
        .icon("ChatIcon")
        .disabled(!allowed);
        let message = if allowed {
            message
        } else {
            message.detail(needs_admin)
        };
        let mut sign_out = MenuItem::new(
            label("processes.user.signOut.action"),
            FrontendAction::Dialog(
                "signOut".into(),
                json!({
                    "name": row.title,
                    "user": session.user,
                    "domain": session.domain,
                    "sessions": sessions,
                    "current": heading.current,
                }),
            ),
        )
        .icon("SignOutIcon")
        .disabled(!allowed);
        sign_out = if allowed {
            sign_out.danger()
        } else {
            sign_out.detail(label("processes.user.signOut.needsAdmin"))
        };
        vec![
            connect,
            disconnect,
            sign_out,
            message,
            MenuItem::separator(),
            MenuItem::new(
                label("processes.user.manage"),
                FrontendAction::Invoke(crate::app_command::UiCommand::OpenUserAccounts),
            )
            .icon("AccountsIcon"),
        ]
    }

    /// Signs the user of a confirmed `signOut` dialog out. A fixture never
    /// asks for it; a test control (`resolve`) answers in its place.
    pub(in crate::frontend) fn sign_out_user(
        &mut self,
        args: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.busy.contains("signOut") {
            return;
        }
        self.overlay.busy.insert("signOut".into());
        self.overlay.sign_out_name = Some(text(&args, "name").to_owned());
        if self.options.fixture.is_some() {
            return;
        }
        let user = text(&args, "user").to_owned();
        let domain = text(&args, "domain").to_owned();
        let sessions = args["sessions"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()))
                    .collect()
            })
            .unwrap_or_default();
        self.request(
            crate::app_command::AppCommand::SignOutUser {
                user,
                domain,
                sessions,
            },
            None,
            crate::app_command::RequestMeta::default(),
            window,
            cx,
        );
    }

    /// The answer to signing a user out: a notice either way. Signing the
    /// own user out ends Argus with the session, usually before it shows.
    pub(in crate::frontend) fn signed_out(
        &mut self,
        failure: Option<(&crate::app_command::HostActionError, &str)>,
    ) {
        self.overlay.busy.remove("signOut");
        let name = self.overlay.sign_out_name.take().unwrap_or_default();
        self.session_action_notice("processes.user.signOut", &name, failure);
    }

    /// What the user of a session answered to the message sent to it, by the
    /// answer's name: the notice says which.
    pub(in crate::frontend) fn session_messaged(&mut self, name: &str, answer: &str) {
        let text = match argus_core::sessions::MessageAnswer::parse(answer) {
            answer @ (argus_core::sessions::MessageAnswer::Ok
            | argus_core::sessions::MessageAnswer::Cancel) => argus_core::tr!(
                "processes.user.message.answered",
                name = name,
                response = label(&format!("processes.user.answer.{}", answer.key()))
            ),
            argus_core::sessions::MessageAnswer::None => {
                argus_core::tr!("processes.user.message.timeout", name = name)
            }
        };
        self.notify_toast(ToastKind::Info, text);
    }

    /// The answer to connecting or disconnecting a session, to a message
    /// sent to one, or to signing a user out: a notice either way, worded by
    /// the texts under `texts` (`done`, `denied`, `gone`, `failed`) and
    /// naming the session. Signing the own session out ends Argus with it,
    /// usually before it shows.
    pub(in crate::frontend) fn session_action_notice(
        &mut self,
        texts: &str,
        name: &str,
        failure: Option<(&crate::app_command::HostActionError, &str)>,
    ) {
        let said = |text: &str, error: Option<&str>| {
            let key = format!("{texts}.{text}");
            match error {
                None => argus_core::i18n::format(&key, &[("name", &name)]),
                Some(error) => {
                    argus_core::i18n::format(&key, &[("name", &name), ("error", &error)])
                }
            }
        };
        match failure {
            None => {
                let done = said("done", None);
                self.notify_toast_for(ToastKind::Success, done, 2500);
            }
            Some((error, message)) => {
                let text = match error.kind() {
                    "accessDenied" => said("denied", None),
                    "notFound" => said("gone", None),
                    _ => said("failed", Some(message)),
                };
                self.notify_toast(ToastKind::Error, text);
            }
        }
    }

    /// The setting's choice: automatic, always or never.
    pub(in crate::frontend) fn user_grouping_setting(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.user_grouping();
        self.select(
            "settings-group-by-user",
            label("settings.userGroups.title"),
            UserGrouping::ALL
                .iter()
                .map(|mode| label(&format!("settings.userGroups.{}", mode.key())))
                .collect(),
            UserGrouping::ALL.iter().position(|mode| *mode == current),
            false,
            move |this, index, window, cx| {
                this.preference(
                    model::USER_GROUPING,
                    json!(UserGrouping::ALL[index].key()),
                    window,
                    cx,
                );
            },
            cx,
        )
    }
}
