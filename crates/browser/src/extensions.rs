//! A deliberately small subset of unpacked MV3 content scripts. Resolve
//! assets once at install time. Never let a web page choose a local path.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
};
use url::Url;

pub const MAX_EXTENSIONS: usize = 8;
const BYTES: usize = 256 * 1024;

#[derive(Default, Serialize, Deserialize)]
pub struct Injection {
    pub css: Vec<String>,
    pub worlds: Vec<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Installed {
    pub path: PathBuf,
    pub digest: [u8; 32],
    pub enabled: bool,
}
#[derive(Clone)]
pub struct Extension {
    pub path: PathBuf,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    rules: Vec<Rule>,
    manifest: String,
}
#[derive(Clone)]
struct Rule {
    matches: Vec<Pattern>,
    excludes: Vec<Pattern>,
    css: Vec<String>,
    js: Vec<String>,
}
#[derive(Clone)]
struct Pattern {
    scheme: String,
    host: String,
    path: regex::Regex,
}
impl Pattern {
    fn parse(raw: &str) -> Result<Self> {
        let raw = if raw == "<all_urls>" { "*://*/*" } else { raw };
        let (scheme, rest) = raw.split_once("://").context("Invalid site pattern")?;
        let (host, path) = rest
            .split_once('/')
            .context("Missing path in site pattern")?;
        ensure!(
            matches!(scheme, "https" | "http" | "*") && raw.len() <= 2048,
            "Only web match patterns are supported"
        );
        let base = host.strip_prefix("*.").unwrap_or(host);
        ensure!(
            host == "*"
                || (!base.is_empty()
                    && base
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))),
            "Invalid extension host"
        );
        let path = path
            .split('*')
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join(".*");
        Ok(Self {
            scheme: scheme.into(),
            host: host.to_ascii_lowercase(),
            path: regex::Regex::new(&format!("^/{path}$"))?,
        })
    }
    fn applies(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or("");
        let end = &url[url::Position::BeforePath..url::Position::AfterQuery];
        (self.scheme == "*" || self.scheme == url.scheme())
            && (self.host == "*"
                || host == self.host
                || self.host.strip_prefix("*.").is_some_and(|base| {
                    host == base
                        || host
                            .strip_suffix(base)
                            .is_some_and(|prefix| prefix.ends_with('.'))
                }))
            && self.path.is_match(end)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    matches: Vec<String>,
    #[serde(default)]
    exclude_matches: Vec<String>,
    #[serde(default)]
    css: Vec<String>,
    #[serde(default)]
    js: Vec<String>,
    run_at: Option<String>,
    world: Option<String>,
    #[serde(default)]
    all_frames: bool,
}

fn read(root: &Path, file: &str, budget: &mut usize) -> Result<String> {
    ensure!(
        !file.contains(['\\', ':'])
            && Path::new(file)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "Invalid extension file path"
    );
    let path = root
        .join(file)
        .canonicalize()
        .with_context(|| format!("Cannot find {file}"))?;
    ensure!(
        path.starts_with(root) && path.is_file(),
        "Extension file outside its folder"
    );
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(*budget as u64 + 1)
        .read_to_string(&mut text)?;
    ensure!(text.len() <= *budget, "Extension exceeds 256 KiB");
    *budget -= text.len();
    Ok(text)
}

impl Extension {
    pub fn load(folder: &Path) -> Result<Self> {
        let path = folder
            .canonicalize()
            .context("Choose an existing extension folder")?;
        let mut budget = BYTES;
        let manifest = read(&path, "manifest.json", &mut budget)?;
        let json: serde_json::Value = serde_json::from_str(&manifest)?;
        ensure!(
            json["manifest_version"] == 3,
            "Only unpacked Manifest V3 extensions are supported"
        );
        let name = json["name"]
            .as_str()
            .context("Missing extension name")?
            .to_string();
        let version = json["version"]
            .as_str()
            .context("Missing version")?
            .to_string();
        ensure!(
            !name.is_empty() && name.len() <= 160 && version.len() <= 64,
            "Invalid name or version"
        );
        for key in json.as_object().unwrap().keys() {
            match key.as_str() {
                "manifest_version" | "name" | "version" | "version_name" | "description"
                | "icons" | "author" | "homepage_url" | "short_name" | "content_scripts" => {}
                "permissions" | "host_permissions"
                    if json[key].as_array().is_some_and(Vec::is_empty) => {}
                _ => anyhow::bail!("Unsupported manifest feature: {key}"),
            }
        }
        let specs: Vec<Script> = serde_json::from_value(json["content_scripts"].clone())
            .context("Expected content_scripts")?;
        ensure!(
            !specs.is_empty() && specs.len() <= 32,
            "Expected 1–32 content scripts"
        );
        let mut rules = vec![];
        let mut patterns = 0;
        for spec in specs {
            ensure!(
                !spec.all_frames
                    && matches!(spec.world.as_deref(), None | Some("ISOLATED"))
                    && matches!(
                        spec.run_at.as_deref(),
                        None | Some("document_idle" | "document_end")
                    ),
                "Only isolated, top-level end or idle scripts are supported"
            );
            patterns += spec.matches.len() + spec.exclude_matches.len();
            ensure!(
                !spec.matches.is_empty()
                    && patterns <= 64
                    && (1..=32).contains(&(spec.css.len() + spec.js.len())),
                "Invalid file count or match patterns"
            );
            let parse = |v: Vec<String>| {
                v.iter()
                    .map(|s| Pattern::parse(s))
                    .collect::<Result<Vec<_>>>()
            };
            let mut files = |v: Vec<String>| {
                v.iter()
                    .map(|s| read(&path, s, &mut budget))
                    .collect::<Result<Vec<_>>>()
            };
            rules.push(Rule {
                matches: parse(spec.matches)?,
                excludes: parse(spec.exclude_matches)?,
                css: files(spec.css)?,
                js: files(spec.js)?,
            });
        }
        Ok(Self {
            path,
            name,
            version,
            manifest,
            enabled: true,
            rules,
        })
    }
    pub fn installed(&self) -> Installed {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for text in std::iter::once(&self.manifest)
            .chain(self.rules.iter().flat_map(|r| r.css.iter().chain(&r.js)))
        {
            hash.update((text.len() as u64).to_le_bytes());
            hash.update(text.as_bytes());
        }
        Installed {
            path: self.path.clone(),
            digest: hash.finalize().into(),
            enabled: self.enabled,
        }
    }
    pub fn summary(&self) -> String {
        let sites = self
            .rules
            .iter()
            .flat_map(|r| r.matches.iter().map(|p| p.host.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        let kind = if self.rules.iter().any(|r| !r.js.is_empty()) {
            "JavaScript"
        } else {
            "CSS only"
        };
        format!("{kind} · {sites}")
    }
}
impl Injection {
    pub fn for_page(installed: &[Extension], url: &Url, scripts: bool) -> Self {
        let mut result = Self::default();
        if !matches!(url.scheme(), "https" | "http") {
            return result;
        }
        for extension in installed.iter().filter(|e| e.enabled).take(MAX_EXTENSIONS) {
            let mut code = vec![];
            for rule in &extension.rules {
                if rule.matches.iter().any(|p| p.applies(url))
                    && !rule.excludes.iter().any(|p| p.applies(url))
                {
                    result.css.extend(rule.css.iter().cloned());
                    if scripts && url.scheme() == "https" {
                        code.extend(rule.js.iter().cloned());
                    }
                }
            }
            if !code.is_empty() {
                let json = serde_json::to_string(&extension.manifest).unwrap();
                code.insert(0,format!("globalThis.chrome = {{runtime: {{getManifest: () => JSON.parse({json})}}}};"));
                result.worlds.push(code);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::write;
    fn manifest(root: &Path) {
        write(root.join("manifest.json"),r#"{
          "name":"Contrast", "version":"1.0","manifest_version":3,
          "content_scripts":[{"matches":["*://*.example.org/articles/*"],"exclude_matches":["https://example.org/articles/internal*"],"css":["color.css"],"js":["main.js"]}]
        }"#).unwrap();
        write(root.join("color.css"), "body{color:red}").unwrap();
        write(
            root.join("main.js"),
            "console.log(chrome.runtime.getManifest().name)",
        )
        .unwrap();
    }
    #[test]
    fn matches_final_site_and_keeps_web_permission_boundary() {
        let tmp = tempfile::tempdir().unwrap();
        manifest(tmp.path());
        let installed = [Extension::load(tmp.path()).unwrap()];
        let plan = |url: &str, scripts| {
            Injection::for_page(&installed, &Url::parse(url).unwrap(), scripts)
        };
        for blocked in [
            "https://notexample.org/articles/1",
            "https://example.org/articles/internal?x",
            "file:///articles/a",
            "about:tarnish",
            "https://example.org/",
        ] {
            let inject = plan(blocked, true);
            assert!(inject.css.is_empty() && inject.worlds.is_empty());
        }
        for allowed in [
            "https://example.org/articles/1",
            "https://a.example.org/articles/2?x#fragment",
        ] {
            assert_eq!(plan(allowed, false).css, ["body{color:red}"]);
            assert!(plan(allowed, false).worlds.is_empty());
            let inject = plan(allowed, true);
            assert_eq!(inject.worlds.len(), 1);
            let mut page =
                tarnish_engine::Engine::parse(Url::parse(allowed).unwrap(), "<body>Hello");
            page.load(Default::default(), false);
            page.execute_with_content_scripts(&Default::default(), &inject.worlds);
            assert_eq!(
                page.layout(tarnish_engine::View::new(100, 100)).console,
                ["Contrast"]
            );
        }
        assert!(
            plan("http://example.org/articles/a", true)
                .worlds
                .is_empty()
        );
    }
    #[test]
    fn rejects_unsupported_or_escaping_extensions_and_detects_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("extension");
        std::fs::create_dir(&dir).unwrap();
        manifest(&dir);
        let original = Extension::load(&dir).unwrap().installed();
        write(dir.join("main.js"), "console.log('changed')").unwrap();
        assert_ne!(
            original.digest,
            Extension::load(&dir).unwrap().installed().digest
        );
        let path = dir.join("manifest.json");
        let json = std::fs::read_to_string(&path).unwrap();
        write(tmp.path().join("outside.js"), "bad").unwrap();
        write(&path, json.replace("main.js", "../outside.js")).unwrap();
        assert!(Extension::load(&dir).is_err());
        write(
            &path,
            json.replace(
                "\"manifest_version\":3",
                "\"manifest_version\":3,\"permissions\":[\"tabs\"]",
            ),
        )
        .unwrap();
        assert!(Extension::load(&dir).is_err());
    }
}
