use std::collections::HashMap;

use argus_core::ProcessRow;
use argus_core::sessions::LogonSession;
use serde_json::Value;

use crate::collation;

/// The `section` of a user group's heading.
pub const USER_SECTION: &str = "user";
/// The preference that groups the process list by user (`UserGrouping`).
pub const USER_GROUPING: &str = "groupByUser";
/// The preference listing the folded user groups.
pub const USER_FOLDS: &str = "collapsedUsers";

/// When the process list is grouped by user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserGrouping {
    /// While more than one session is signed in; the choice until one is saved.
    Auto,
    On,
    Off,
}

impl UserGrouping {
    pub const ALL: [Self; 3] = [Self::Auto, Self::On, Self::Off];

    pub fn parse(value: &Value) -> Self {
        match value.as_str() {
            Some("on") => Self::On,
            Some("off") => Self::Off,
            _ => Self::Auto,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    /// Whether the list is grouped while `sessions` sessions are signed in.
    /// With no session known there is nobody to group by.
    pub fn groups(self, sessions: usize) -> bool {
        match self {
            Self::Auto => sessions > 1,
            Self::On => sessions > 0,
            Self::Off => false,
        }
    }
}

/// What a user group's heading shows besides its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserHeading {
    /// The sessions nobody is signed in to: session 0 with the services, and
    /// a session at the sign-in screen.
    pub system: bool,
    /// The user of the session the interface runs in.
    pub current: bool,
    /// Signed in, with no display or remote client attached to the session.
    pub disconnected: bool,
    /// The account's place among the signed-in accounts: the heading's
    /// colour, which the groups of one account's sessions share.
    pub tone: usize,
}

impl UserHeading {
    /// Whether the session can be connected now, as Task Manager's
    /// "Connect" does: any session but the interface's own, whether it is
    /// signed in with no display or client attached or already has one.
    pub fn connectable(self) -> bool {
        !self.system && !self.current
    }

    /// Whether the session can be disconnected now, as Task Manager's
    /// "Disconnect" does: a display or remote client is attached to it. The
    /// interface's own session among them, which disconnects as the Start
    /// menu's "Disconnect" does.
    pub fn disconnectable(self) -> bool {
        !self.system && !self.disconnected
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserGroup {
    /// Stable across samples and restarts: `user:<domain>\<name>:<session>`
    /// in lowercase, or `system`.
    pub id: String,
    /// The account behind the group, `user:<domain>\<name>` in lowercase:
    /// the same for the groups of each of its sessions.
    pub account: String,
    /// The account name, after its domain where another user has the same
    /// name; empty for the system's group.
    pub name: String,
    /// The session the group stands for; `None` for the system's group.
    pub session: Option<u32>,
    pub heading: UserHeading,
}

/// The sessions users are signed in to, as the groups of the process list,
/// one per session as the Users page of Task Manager lists them: a user at
/// the console and over a remote connection, or on two remote connections,
/// gets a group each. A process belongs to the user of its session, and to
/// the system where nobody is signed in to that session. The interface's own
/// session comes first, the others follow by user name and session number,
/// the system's group is last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserGroups {
    pub(super) groups: Vec<UserGroup>,
    /// O(1) session lookup for large RDS / Terminal Server process lists.
    session_map: HashMap<u32, usize>,
}

/// The key of a session's account. Account names compare without case.
fn account_key(session: &LogonSession) -> String {
    format!(
        "user:{}\\{}",
        session.domain.to_lowercase(),
        session.user.to_lowercase()
    )
}

impl UserGroups {
    pub fn new(sessions: &[LogonSession]) -> Self {
        // The signed-in sessions in the order of their groups: the
        // interface's own session, then by account name, then by number.
        let mut signed_in: Vec<(&LogonSession, String)> = sessions
            .iter()
            .filter(|session| !session.user.is_empty())
            .map(|session| (session, account_key(session)))
            .collect();
        signed_in.sort_by(|(a, a_key), (b, b_key)| {
            b.current
                .cmp(&a.current)
                .then_with(|| collation::compare(&a.user, &b.user))
                .then_with(|| a_key.cmp(b_key))
                .then_with(|| a.id.cmp(&b.id))
        });
        // Each account's place, in order of first appearance: its colour.
        let mut tones: HashMap<&str, usize> = HashMap::new();
        for (_, key) in &signed_in {
            let next = tones.len();
            tones.entry(key.as_str()).or_insert(next);
        }
        // The accounts behind each name, in lowercase: a name shared by
        // several accounts tells apart by its domain. And how each account
        // is spelled, as the session manager listed it first: one spelling
        // for all of its sessions' groups.
        let mut named: HashMap<String, Vec<String>> = HashMap::new();
        let mut spelled: HashMap<String, (&str, &str)> = HashMap::new();
        for session in sessions.iter().filter(|session| !session.user.is_empty()) {
            let key = account_key(session);
            spelled
                .entry(key.clone())
                .or_insert((&session.domain, &session.user));
            let accounts = named.entry(session.user.to_lowercase()).or_default();
            if !accounts.contains(&key) {
                accounts.push(key);
            }
        }
        let mut groups = Vec::with_capacity(signed_in.len() + 1);
        let mut session_map = HashMap::with_capacity(signed_in.len());
        for (session, key) in &signed_in {
            let index = groups.len();
            session_map.entry(session.id).or_insert(index);
            let (domain, user) = spelled[key.as_str()];
            let shared = named[&session.user.to_lowercase()].len() > 1;
            groups.push(UserGroup {
                id: format!("{key}:{}", session.id),
                account: key.clone(),
                name: if shared && !domain.is_empty() {
                    format!("{domain}\\{user}")
                } else {
                    user.to_string()
                },
                session: Some(session.id),
                heading: UserHeading {
                    current: session.current,
                    disconnected: session.disconnected,
                    tone: tones[key.as_str()],
                    ..Default::default()
                },
            });
        }
        groups.push(UserGroup {
            id: "system".into(),
            account: String::new(),
            name: String::new(),
            session: None,
            heading: UserHeading {
                system: true,
                ..Default::default()
            },
        });
        Self {
            groups,
            session_map,
        }
    }

    /// The sessions to group the list by under `mode`, if it groups the list
    /// now.
    pub fn grouping(sessions: &[LogonSession], mode: UserGrouping) -> Option<Self> {
        if mode == UserGrouping::Off {
            return None;
        }
        let users = Self::new(sessions);
        mode.groups(users.sessions()).then_some(users)
    }

    /// How many accounts are signed in.
    pub fn users(&self) -> usize {
        let mut accounts: Vec<&str> = Vec::new();
        for group in self.groups.iter().filter(|group| group.session.is_some()) {
            if !accounts.contains(&group.account.as_str()) {
                accounts.push(&group.account);
            }
        }
        accounts.len()
    }

    /// How many sessions are signed in.
    pub fn sessions(&self) -> usize {
        self.groups.len() - 1
    }

    pub(super) fn group_of_session(&self, session: Option<u32>) -> usize {
        session
            .and_then(|session| self.session_map.get(&session).copied())
            .unwrap_or(self.groups.len() - 1)
    }

    pub(super) fn group_of(&self, process: &ProcessRow) -> usize {
        self.group_of_session(Some(process.session_id))
    }

    /// The id of the group a process belongs to.
    pub fn id_of(&self, process: &ProcessRow) -> &str {
        &self.groups[self.group_of(process)].id
    }

    /// The session of the group `id`: one for a user's group, none for the
    /// system's group or an unknown one.
    pub fn sessions_of(&self, id: &str) -> Vec<u32> {
        self.groups
            .iter()
            .find(|group| group.id == id)
            .and_then(|group| group.session)
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{LogonSession, UserGrouping, UserGroups};

    fn session(
        id: u32,
        user: &str,
        domain: &str,
        current: bool,
        disconnected: bool,
    ) -> LogonSession {
        LogonSession {
            id,
            user: user.into(),
            domain: domain.into(),
            current,
            disconnected,
        }
    }

    #[test]
    fn each_session_of_one_account_is_a_group_with_the_accounts_colour() {
        // Ada at the console (the interface's session) and over a remote
        // connection, in another case; a session at the sign-in screen has
        // no user.
        let sessions = [
            session(4, "ada", "pc", false, true),
            session(1, "Ada", "PC", true, false),
            session(5, "", "", false, false),
        ];
        let users = UserGroups::new(&sessions);
        assert_eq!(users.users(), 1);
        assert_eq!(users.sessions(), 2);
        assert_eq!(users.groups.len(), 3);
        let ids: Vec<&str> = users.groups.iter().map(|group| group.id.as_str()).collect();
        assert_eq!(ids, ["user:pc\\ada:1", "user:pc\\ada:4", "system"]);
        // Spelled as the session manager listed the account first.
        assert_eq!(users.groups[0].name, "ada");
        assert_eq!(users.groups[1].name, "ada");
        assert_eq!(users.groups[0].session, Some(1));
        assert!(users.groups[0].heading.current);
        assert!(!users.groups[0].heading.disconnected);
        assert!(!users.groups[1].heading.current);
        assert!(users.groups[1].heading.disconnected);
        // One account: one colour for both of its groups.
        assert_eq!(users.groups[0].heading.tone, users.groups[1].heading.tone);
        assert_eq!(users.groups[0].account, users.groups[1].account);
        assert!(users.groups[2].heading.system);
        assert_eq!(users.groups[2].session, None);
        // The console session, the interface's own, disconnects; the remote
        // one, signed in with no client attached, connects; the system's
        // group does neither.
        assert!(users.groups[0].heading.disconnectable());
        assert!(!users.groups[0].heading.connectable());
        assert!(users.groups[1].heading.connectable());
        assert!(!users.groups[1].heading.disconnectable());
        assert!(!users.groups[2].heading.disconnectable());
        assert!(!users.groups[2].heading.connectable());
        // Two sessions are enough to group under the automatic choice.
        assert!(UserGrouping::Auto.groups(users.sessions()));
        assert_eq!(users.sessions_of("user:pc\\ada:1"), [1]);
        assert_eq!(users.sessions_of("user:pc\\ada:4"), [4]);
        assert!(users.sessions_of("user:pc\\ada").is_empty());
        assert!(users.sessions_of("system").is_empty());
    }

    #[test]
    fn accounts_come_by_name_and_their_sessions_by_number_each_with_its_own_colour() {
        let sessions = [
            session(7, "Sam", "PC", false, true),
            session(3, "sam", "CORP", false, false),
            session(2, "sam", "pc", true, false),
            session(9, "zoe", "PC", false, false),
        ];
        let users = UserGroups::new(&sessions);
        assert_eq!(users.users(), 3);
        assert_eq!(users.sessions(), 4);
        let listed: Vec<(&str, &str, u32, usize)> = users
            .groups
            .iter()
            .take(4)
            .map(|group| {
                (
                    group.id.as_str(),
                    group.name.as_str(),
                    group.session.unwrap(),
                    group.heading.tone,
                )
            })
            .collect();
        // The interface's session first, then the others by name and by
        // domain; the same name in another domain is another account, told
        // apart by it, and an account keeps its colour across its sessions.
        assert_eq!(
            listed,
            [
                ("user:pc\\sam:2", "PC\\Sam", 2, 0),
                ("user:corp\\sam:3", "CORP\\sam", 3, 1),
                ("user:pc\\sam:7", "PC\\Sam", 7, 0),
                ("user:pc\\zoe:9", "zoe", 9, 2),
            ]
        );
        assert_eq!(users.groups[4].id, "system");
        assert_eq!(users.sessions_of("user:pc\\sam:7"), [7]);
        assert!(users.sessions_of("user:pc\\sam").is_empty());
        // Every session but the interface's own connects, connected or not,
        // as Task Manager offers it; only a connected one disconnects.
        let offer: Vec<(bool, bool)> = users.groups[..4]
            .iter()
            .map(|group| (group.heading.connectable(), group.heading.disconnectable()))
            .collect();
        assert_eq!(
            offer,
            [(false, true), (true, true), (true, false), (true, true)]
        );
        assert!(!users.groups[4].heading.connectable());
    }
}
