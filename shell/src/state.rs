use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Social {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
}

/// One piece of ANSI art the site serves, from `static/ansi/`.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Art {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Fortune {
    #[serde(default)]
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    #[serde(default)]
    pub uptime: String,
    #[serde(default, alias = "loadAverage")]
    pub load_average: String,
    #[serde(default, alias = "motdSuggestion")]
    pub motd_suggestion: String,
    #[serde(default, alias = "nodeName")]
    pub node_name: String,
    #[serde(default, alias = "currentDate")]
    pub current_date: String,
    #[serde(default)]
    pub bio: String,
}

impl Default for SystemInfo {
    fn default() -> Self {
        Self {
            uptime: "unknown".to_string(),
            load_average: "0.00".to_string(),
            motd_suggestion: "help".to_string(),
            node_name: "node".to_string(),
            current_date: "".to_string(),
            bio: "".to_string(),
        }
    }
}

/// Where the visitor is in the login flow, the BBS, or the editor. The browser
/// writes these too, so every value it sends has a variant here: a string the
/// enum does not know fails the whole state's deserialisation. The wire format is
/// the SCREAMING_SNAKE_CASE name, which is what the JavaScript has always used.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoginState {
    #[default]
    Uninitialized,
    Boot,
    Login,
    Authenticating,
    Password,
    Prompt,
    Mail,
    Message,
    Editing,
    BbsMain,
    BbsPause,
    BbsPosts,
    BbsCategories,
}

impl LoginState {
    /// The BBS screens, which take their own keys and are not the prompt.
    pub fn is_bbs(self) -> bool {
        matches!(
            self,
            LoginState::BbsMain
                | LoginState::BbsPause
                | LoginState::BbsPosts
                | LoginState::BbsCategories
        )
    }

    /// The name the browser uses for this state. serde writes the same string.
    pub fn as_str(self) -> &'static str {
        match self {
            LoginState::Uninitialized => "UNINITIALIZED",
            LoginState::Boot => "BOOT",
            LoginState::Login => "LOGIN",
            LoginState::Authenticating => "AUTHENTICATING",
            LoginState::Password => "PASSWORD",
            LoginState::Prompt => "PROMPT",
            LoginState::Mail => "MAIL",
            LoginState::Message => "MESSAGE",
            LoginState::Editing => "EDITING",
            LoginState::BbsMain => "BBS_MAIN",
            LoginState::BbsPause => "BBS_PAUSE",
            LoginState::BbsPosts => "BBS_POSTS",
            LoginState::BbsCategories => "BBS_CATEGORIES",
        }
    }
}

impl std::fmt::Display for LoginState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod login_state_tests {
    use super::LoginState;

    /// Every value the browser writes, as it writes them. A name the enum does
    /// not know would fail the whole state's deserialisation.
    #[test]
    fn every_name_the_browser_sends_is_a_login_state() {
        for name in [
            "UNINITIALIZED",
            "BOOT",
            "LOGIN",
            "AUTHENTICATING",
            "PASSWORD",
            "PROMPT",
            "MAIL",
            "MESSAGE",
            "EDITING",
            "BBS_MAIN",
            "BBS_PAUSE",
            "BBS_POSTS",
            "BBS_CATEGORIES",
        ] {
            let parsed: LoginState = serde_json::from_str(&format!("\"{}\"", name))
                .unwrap_or_else(|e| panic!("{} did not parse: {}", name, e));
            assert_eq!(parsed.as_str(), name);
            assert_eq!(parsed.to_string(), name);
        }
    }

    #[test]
    fn only_the_bbs_screens_count_as_bbs() {
        assert!(LoginState::BbsMain.is_bbs());
        assert!(LoginState::BbsCategories.is_bbs());
        assert!(!LoginState::Prompt.is_bbs());
        assert!(!LoginState::Password.is_bbs());
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SystemState {
    pub cwd: String,
    pub current_user: String,
    pub login_state: LoginState,
    #[serde(default)]
    pub posts: Vec<Post>,
    #[serde(default)]
    pub pages: Vec<Page>,
    #[serde(default)]
    pub socials: Vec<Social>,
    #[serde(default)]
    pub art: Vec<Art>,
    #[serde(default)]
    pub fortunes: Vec<Fortune>,
    #[serde(default)]
    pub system_info: SystemInfo,
    pub version: String,
    pub return_state: LoginState,
    #[serde(default)]
    pub booted: bool,
    #[serde(default)]
    pub is_authenticated: bool,
    #[serde(default)]
    pub debug_mode: bool,
    pub mail_recipient: Option<String>,
    /// Command history, owned here rather than in the display: the shell is
    /// what remembers, and a JS array was a second source of truth.
    #[serde(default)]
    pub history: Vec<String>,
    /// -1 means "not currently walking history".
    #[serde(default)]
    pub hist_index: i32,
    /// Lines of matrix rain still to emit; the display just paces the ticks.
    #[serde(default)]
    pub matrix_remaining: i32,
    #[serde(default)]
    pub matrix_mode: String,
    /// The line editor's buffer, while an edit is in progress. In state
    /// because the kernel is stateless and an edit spans many calls.
    #[serde(default)]
    pub editor: crate::editor::Editor,
    /// The exit status of the last command, as `echo $?` reports it.
    ///
    /// In state because the kernel is stateless — state in, state out — so a
    /// module-level value would not survive a round trip through the browser.
    #[serde(default)]
    pub last_exit: u8,
    /// How many columns the terminal currently has. The display measures its
    /// own width and tells the shell, so anything that draws a box, wraps text
    /// or generates a line of rain draws to the width that exists rather than
    /// to a constant nobody has revisited since the site was ported.
    #[serde(default = "default_cols")]
    pub cols: usize,
}

/// One logged-on session, as `who` reports it.
pub struct Session {
    pub user: String,
    pub line: String,
    pub from: String,
}

/// Eighty columns, for a caller that has not measured. The classic terminal
/// size, and the one the content was laid out against.
pub const fn default_cols() -> usize {
    80
}

impl SystemState {
    /// The sessions the node reports as online.
    ///
    /// One list, because three commands used to report three different numbers:
    /// `who` listed two, `uptime` said four, and `stats` computed something
    /// unrelated to either. A visitor comparing them saw a contradiction.
    pub fn online_sessions(&self) -> Vec<Session> {
        let mut sessions = vec![Session {
            user: self.current_user.clone(),
            line: "tty1".to_string(),
            from: "127.0.0.1".to_string(),
        }];
        for (user, line, from) in [
            ("sysop", "pts/0", "remote.uplink"),
            ("wizard", "pts/1", "127.0.0.2"),
        ] {
            if self.current_user != user {
                sessions.push(Session {
                    user: user.to_string(),
                    line: line.to_string(),
                    from: from.to_string(),
                });
            }
        }
        sessions
    }

    /// Remember a command, trimming the oldest past `MAX_HISTORY`.
    pub fn push_history(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        // Consecutive repeats are noise; a real shell does not store them twice.
        if self.history.last().map(String::as_str) == Some(line) {
            self.hist_index = -1;
            return;
        }
        self.history.push(line.to_string());
        let len = self.history.len();
        if len > MAX_HISTORY {
            self.history.drain(0..len - MAX_HISTORY);
        }
        self.hist_index = -1;
    }

    /// Step back through history. Returns the entry to show, if any.
    pub fn history_prev(&mut self) -> Option<String> {
        if self.history.is_empty() {
            return None;
        }
        if self.hist_index == -1 {
            self.hist_index = self.history.len() as i32 - 1;
        } else if self.hist_index > 0 {
            self.hist_index -= 1;
        }
        self.history.get(self.hist_index as usize).cloned()
    }

    /// Step forward through history. Returns the entry to show, or `None` once
    /// past the end, which the display reads as "clear the line".
    pub fn history_next(&mut self) -> Option<String> {
        if self.hist_index == -1 {
            return None;
        }
        if (self.hist_index as usize) < self.history.len() - 1 {
            self.hist_index += 1;
            return self.history.get(self.hist_index as usize).cloned();
        }
        self.hist_index = -1;
        None
    }
}

pub const MAX_HISTORY: usize = 100;

/// The history a first visit starts with: a few commands worth trying.
pub const DEFAULT_HISTORY: &[&str] = &[
    "help",
    "ls -l /pages",
    "cat bio",
    "whoami",
    "date",
    "fortune",
    "bbs",
    "curl https://jsonplaceholder.typicode.com/posts/1",
];

impl Default for SystemState {
    fn default() -> Self {
        Self {
            cwd: "/".to_string(),
            current_user: "guest".to_string(),
            login_state: LoginState::Uninitialized,
            posts: Vec::new(),
            pages: Vec::new(),
            socials: Vec::new(),
            art: Vec::new(),
            fortunes: Vec::new(),
            system_info: SystemInfo::default(),
            version: "2.0.26-LNX".to_string(),
            return_state: LoginState::Prompt,
            booted: false,
            is_authenticated: false,
            debug_mode: false,
            mail_recipient: None,
            history: Vec::new(),
            hist_index: -1,
            matrix_remaining: 0,
            matrix_mode: String::new(),
            editor: crate::editor::Editor::default(),
            last_exit: 0,
            cols: default_cols(),
        }
    }
}
