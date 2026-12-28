//! The normal window owns one exclusive profile lock. Private windows never
//! open this directory, even for reading. Do not persist any renderer state.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Provider {
    #[default]
    DuckDuckGo,
    Wikipedia,
    Brave,
    Off,
}
impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Wikipedia => "Wikipedia",
            Self::Brave => "Brave Search",
            Self::Off => "URLs only",
        }
    }
    pub fn search(self, q: &str) -> Result<Url> {
        let (endpoint, name) = match self {
            Self::DuckDuckGo => ("https://html.duckduckgo.com/html/", "q"),
            Self::Wikipedia => ("https://en.wikipedia.org/w/index.php", "search"),
            Self::Brave => ("https://search.brave.com/search", "q"),
            Self::Off => anyhow::bail!("Search is disabled. Enter an address or change Settings."),
        };
        let mut url = Url::parse(endpoint)?;
        url.query_pairs_mut().append_pair(name, q);
        Ok(url)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Visit {
    pub title: String,
    pub url: Url,
    pub at: u64,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SavedTab {
    #[serde(default)]
    pub pinned: bool,
    pub url: Url,
    pub zoom: f32,
    pub scroll: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub bookmarks: Vec<(Url, String)>,
    pub history: Vec<Visit>,
    pub save_history: bool,
    pub restore: bool,
    pub tabs: Vec<SavedTab>,
    pub selected: usize,
    pub provider: Provider,
    pub theme: tarnish_engine::PageTheme,
    pub split_keys: [char; 4],
    pub ram: crate::memory::Limit,
    pub extensions: Vec<crate::extensions::Installed>,
    pub zoom: f32,
    pub cookies: bool,
    pub show_shortcuts: bool,
    pub show_landscape: bool,
    pub images: bool,
    pub filter_exceptions: std::collections::HashSet<String>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            bookmarks: vec![],
            history: vec![],
            save_history: true,
            restore: false,
            tabs: vec![],
            selected: 0,
            provider: Provider::default(),
            theme: tarnish_engine::PageTheme::Original,
            split_keys: ['H', 'V', 'G', 'U'],
            ram: Default::default(),
            extensions: vec![],
            zoom: 1.,
            cookies: false,
            show_shortcuts: true,
            show_landscape: true,
            images: true,
            filter_exceptions: Default::default(),
        }
    }
}

struct Storage {
    path: PathBuf,
    _lock: File,
}
pub struct Profile {
    pub state: State,
    storage: Option<Storage>,
    dirty: bool,
    pub warning: Option<String>,
}
fn storable(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "file" | "about")
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= 8192
}
const FILE_LIMIT: u64 = 16 * 1024 * 1024;
impl Profile {
    pub fn private() -> Self {
        Self {
            state: State::default(),
            storage: None,
            dirty: false,
            warning: None,
        }
    }
    pub fn open(private: bool) -> Self {
        if private {
            return Self::private();
        }
        let root = dirs::data_local_dir().context("Data directory unavailable");
        root.and_then(|dir| Self::at(dir.join("tarnish")))
            .unwrap_or_else(|e| Self {
                warning: Some(format!("Private session. Profile unavailable. {e}")),
                ..Self::private()
            })
    }
    pub fn vault_path(&self) -> Option<PathBuf> {
        self.storage
            .as_ref()
            .map(|s| s.path.with_file_name("vault.age"))
    }
    pub fn persistent(&self) -> bool {
        self.storage.is_some()
    }
    fn at(root: PathBuf) -> Result<Self> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("profile.lock"))?;
        lock.try_lock().context("Another window owns the profile")?;
        let path = root.join("profile-v1.json");
        let mut state: State = match File::open(&path) {
            Ok(file) => {
                let mut buf = vec![];
                file.take(FILE_LIMIT + 1).read_to_end(&mut buf)?;
                ensure!(buf.len() as u64 <= FILE_LIMIT, "Profile too large");
                serde_json::from_slice(&buf)
                    .context("Profile is unreadable, preserving the original")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(e.into()),
        };
        state.zoom = state.zoom.clamp(0.5, 2.5);
        state.history.retain(|item| storable(&item.url));
        state.bookmarks.retain(|(url, _)| storable(url));
        state.tabs.retain(|t| storable(&t.url));
        if !state.save_history {
            state.history.clear();
        }
        if !state.restore {
            state.tabs.clear();
        }
        Ok(Self {
            state,
            storage: Some(Storage { path, _lock: lock }),
            dirty: false,
            warning: None,
        })
    }
    pub fn change(&mut self) -> &mut State {
        self.dirty = true;
        &mut self.state
    }
    pub fn visit(&mut self, url: Url, title: &str) {
        if !self.state.save_history || url.scheme() == "about" || !storable(&url) {
            return;
        }
        let history = &mut self.change().history;
        history.retain(|v| v.url != url);
        history.insert(
            0,
            Visit {
                url,
                title: title.chars().take(256).collect(),
                at: now(),
            },
        );
        history.truncate(1000);
    }
    pub fn save_tabs(&mut self, tabs: Vec<SavedTab>, selected: usize) {
        let tabs: Vec<_> = tabs
            .into_iter()
            .filter(|t| storable(&t.url))
            .take(100)
            .collect();
        if tabs != self.state.tabs || selected != self.state.selected {
            self.change().tabs = tabs;
            self.state.selected = selected;
        }
    }
    pub fn flush(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let Some(store) = self.storage.as_ref() else {
            self.dirty = false;
            return Ok(());
        };
        let bytes = serde_json::to_vec(&self.state)?;
        ensure!(
            bytes.len() as u64 <= FILE_LIMIT,
            "Profile too large to save"
        );
        let root = store.path.parent().unwrap();
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&store.path)?;
        #[cfg(unix)]
        File::open(root)?.sync_all()?;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_profiles_use_original_colors_and_saved_choices_survive() {
        use tarnish_engine::PageTheme::{Dark, Light, Original};

        let tmp = tempfile::tempdir().unwrap();
        let open = || Profile::at(tmp.path().into()).unwrap();
        assert_eq!(open().state.theme, Original);
        assert_eq!(Profile::private().state.theme, Original);
        for theme in [Dark, Light, Original] {
            let mut profile = open();
            profile.change().theme = theme;
            profile.flush().unwrap();
            drop(profile);
            assert_eq!(open().state.theme, theme);
        }
    }

    #[test]
    fn profile_roundtrip_lock_and_recovery() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Profile::at(tmp.path().into());
        let mut p = open().unwrap();
        assert!(open().is_err());
        let u = Url::parse("https://example.test/").unwrap();
        p.change().bookmarks.push((u.clone(), "saved".into()));
        p.visit(u.clone(), "first");
        p.visit(u.clone(), "second");
        p.visit(
            Url::parse("https://user:pass@example.org/").unwrap(),
            "discard",
        );
        p.change().restore = true;
        p.change().theme = tarnish_engine::PageTheme::Dark;
        p.change().ram = crate::memory::Limit::Four;
        p.change().split_keys = ['L', 'V', 'G', 'U'];
        p.save_tabs(
            vec![SavedTab {
                url: u,
                pinned: true,
                zoom: 1.2,
                scroll: 150,
            }],
            0,
        );
        p.flush().unwrap();
        drop(p);
        let p = open().unwrap();
        assert_eq!(p.state.history.len(), 1);
        assert_eq!(p.state.history[0].title, "second");
        assert_eq!(p.state.bookmarks[0].1, "saved");
        assert_eq!(p.state.tabs[0].scroll, 150);
        assert!(p.state.tabs[0].pinned);
        assert_eq!(p.state.theme, tarnish_engine::PageTheme::Dark);
        assert_eq!(p.state.ram, crate::memory::Limit::Four);
        assert_eq!(p.state.split_keys, ['L', 'V', 'G', 'U']);
        drop(p);
        let path = tmp.path().join("profile-v1.json");
        fs::write(&path, b"broken").unwrap();
        assert!(open().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"broken");
    }
    #[test]
    fn private_and_no_search() {
        assert!(Provider::Off.search("sensitive").is_err());
        let mut p = Profile::open(true);
        assert!(!p.persistent());
        p.visit(Url::parse("https://example.test/").unwrap(), "local");
        p.flush().unwrap();
        assert!(Profile::open(true).state.history.is_empty());
    }
}
