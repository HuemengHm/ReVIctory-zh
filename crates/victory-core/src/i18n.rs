//! Language shared by the native launcher and the in-game overlay.
//! English UI text is also the message ID and the fallback for new labels.

use std::cell::Cell;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

include!(concat!(env!("OUT_DIR"), "/ui_catalog.rs"));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Language {
    English,
    SimplifiedChinese,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::SimplifiedChinese];

    /// Autonyms keep the language selector usable in either language.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::SimplifiedChinese => "简体中文",
        }
    }

    pub const fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SimplifiedChinese => "zh-CN",
        }
    }
}

#[cfg(windows)]
fn system_language() -> Language {
    // SAFETY: GetUserDefaultUILanguage takes no arguments and returns a LANGID.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    // The low ten bits of a LANGID identify the primary language (Chinese = 4).
    if id & 0x03ff == 4 {
        Language::SimplifiedChinese
    } else {
        Language::English
    }
}

#[cfg(not(windows))]
fn system_language() -> Language {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    if locale
        .split(['_', '-', '.', '@'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
    {
        Language::SimplifiedChinese
    } else {
        Language::English
    }
}

fn preference_file() -> Option<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    #[cfg(not(windows))]
    let root = root
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    Some(root?.join("revictory").join("ui-language.txt"))
}

fn load(path: Option<&Path>, default: impl FnOnce() -> Language) -> Language {
    path.and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|tag| {
            Language::ALL
                .into_iter()
                .find(|l| l.tag().eq_ignore_ascii_case(tag.trim()))
        })
        .unwrap_or_else(default)
}

fn save(path: &Path, choice: Language) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing preferences directory"))?;
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(file, "{}", choice.tag())?;
    file.persist(path)?;
    Ok(())
}

fn active() -> &'static AtomicU8 {
    static ACTIVE: OnceLock<AtomicU8> = OnceLock::new();
    ACTIVE.get_or_init(|| AtomicU8::new(load(preference_file().as_deref(), system_language) as u8))
}

thread_local! {
    static OVERRIDE: Cell<Option<Language>> = const { Cell::new(None) };
}

/// The current UI language. Drawing frames never needs to read a file after startup.
pub fn language() -> Language {
    OVERRIDE
        .get()
        .unwrap_or_else(|| Language::ALL[active().load(Relaxed) as usize])
}

pub fn tr(source: &str) -> &str {
    label(language().tag(), source)
}

/// Translate a source label with a specific meaning, e.g. "Clear" in a weather list.
pub fn tr_in<'a>(context: &str, source: &'a str) -> &'a str {
    contextual_label(language().tag(), context, source)
}

/// A UI message kept between frames. Labels and formatted messages follow the
/// current language even if the user changes it after the event occurred.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Message {
    Label(&'static str),
    Contextual(&'static str, String),
    Verbatim(String),
    Formatted(Box<[String; Language::ALL.len()]>),
}

impl Message {
    pub fn context(context: &'static str, source: impl Into<String>) -> Self {
        Self::Contextual(context, source.into())
    }

    /// Snapshot only the formatting of an event, once per supported language.
    /// Read counters and perform the actual operation before calling this.
    pub fn new(format: impl Fn() -> String) -> Self {
        Self::Formatted(Box::new(
            Language::ALL.map(|lang| with_language(lang, &format)),
        ))
    }

    pub fn as_str(&self) -> &str {
        self.in_language(language())
    }

    pub fn in_language(&self, lang: Language) -> &str {
        match self {
            Self::Label(source) => label(lang.tag(), source),
            Self::Contextual(context, source) => contextual_label(lang.tag(), context, source),
            Self::Verbatim(value) => value,
            Self::Formatted(values) => &values[lang as usize],
        }
    }
}

impl Default for Message {
    fn default() -> Self {
        Self::Label("")
    }
}

impl From<&'static str> for Message {
    fn from(source: &'static str) -> Self {
        Self::Label(source)
    }
}

impl From<String> for Message {
    fn from(value: String) -> Self {
        Self::Verbatim(value)
    }
}

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Store the text of an event for later display. Arguments must be pure values.
#[macro_export]
macro_rules! message_format {
    ($($arg:tt)+) => {
        $crate::i18n::Message::new(|| $crate::ui_format!($($arg)+))
    };
}

/// Apply the choice immediately. An error means it could not be kept for future runs.
pub fn set_language(choice: Language) -> io::Result<()> {
    active().store(choice as u8, Relaxed);
    let path =
        preference_file().ok_or_else(|| io::Error::other("missing preferences directory"))?;
    save(&path, choice)
}

/// Refresh when returning to the launcher after a child process has changed the language.
pub fn reload_language() -> Language {
    let current = load(preference_file().as_deref(), system_language);
    active().store(current as u8, Relaxed);
    current
}

/// Render or test one language on this thread, independently of the user's preference.
pub fn with_language<R>(choice: Language, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Language>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.set(self.0);
        }
    }
    let _restore = Restore(OVERRIDE.replace(Some(choice)));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_preferences_and_recovers_from_unknown_tags() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("revictory/ui-language.txt");
        let read = || load(Some(&path), || Language::English);
        assert_eq!(read(), Language::English);
        save(&path, Language::SimplifiedChinese).unwrap();
        assert_eq!(read(), Language::SimplifiedChinese);
        save(&path, Language::English).unwrap();
        assert_eq!(
            load(Some(&path), || Language::SimplifiedChinese),
            Language::English
        );
        std::fs::write(&path, "unsupported").unwrap();
        assert_eq!(read(), Language::English);
    }

    #[test]
    fn language_scopes_nest_and_leave_unknown_labels_alone() {
        with_language(Language::English, || {
            with_language(Language::SimplifiedChinese, || {
                assert_eq!(language(), Language::SimplifiedChinese);
                assert_eq!(tr("Language"), "语言");
                assert_eq!(tr("Clear"), "清除");
                assert_eq!(tr_in("weather", "Clear"), "晴朗");
                assert_eq!(tr_in("vehicle", "Clear"), "Clear");
                assert_eq!(tr("new upstream label"), "new upstream label");
            });
            assert_eq!(language(), Language::English);
            assert_eq!(tr("Language"), "Language");
            assert_eq!(tr_in("weather", "Clear"), "Clear");
        });
    }

    #[test]
    fn stored_messages_follow_the_reader_and_keep_user_values_verbatim() {
        let status = with_language(Language::English, || {
            Message::new(|| format!("{} (2)", tr("Language")))
        });
        let name = Message::from("Clear".to_owned());
        for (lang, expected) in [
            (Language::SimplifiedChinese, "语言 (2)"),
            (Language::English, "Language (2)"),
        ] {
            with_language(lang, || {
                assert_eq!(status.as_str(), expected);
                assert_eq!(name.as_str(), "Clear");
            });
        }
    }
}
