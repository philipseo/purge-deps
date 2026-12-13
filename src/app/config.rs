use super::match_rule::{Kind, MatchRule};
use super::presets::{self, DEFAULT_PRESETS, LOCKFILES, Preset};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

/// Runtime options for a purge run.
///
/// Example: `Config::new("./apps")` uses the `js` + `frontend` presets under `./apps`.
#[derive(Debug, Clone)]
pub struct Config {
    pub path: PathBuf,
    pub targets: Vec<String>,
    pub ignore: Vec<String>,
    pub use_gitignore: bool,
    pub dry_run: bool,
    pub presets: Vec<Preset>,
    /// Path-aware rules evaluated after the exact-name HashSet.
    ///
    /// Example: `NameInJsPackage("dist")` from the frontend preset.
    pub extra_rules: Vec<MatchRule>,
    /// Kind of entry each name in `targets` may delete. Missing names are [`Kind::Any`].
    ///
    /// Example: preset `node_modules` is [`Kind::Dir`]; `--lockfiles` adds files.
    pub kinds: HashMap<String, Kind>,
    /// Set by `--lockfiles`: lockfiles are deleted even when git tracks them.
    pub lockfiles: bool,
}

impl Config {
    /// Default directory names to skip (not deleted, not descended into).
    ///
    /// Example: a `src/node_modules` folder is left alone because `src` is ignored.
    pub fn default_ignore() -> Vec<String> {
        vec![
            ".changeset".to_string(),
            ".git".to_string(),
            ".github".to_string(),
            ".husky".to_string(),
            "src".to_string(),
        ]
    }

    /// Config with default `js` + `frontend` presets and gitignore enabled.
    ///
    /// Example: `Config::new(".")` is what `purge-deps` uses with no flags.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let mut config = Self {
            path: path.into(),
            targets: Vec::new(),
            ignore: Self::default_ignore(),
            use_gitignore: true,
            dry_run: false,
            presets: Vec::new(),
            extra_rules: Vec::new(),
            kinds: HashMap::new(),
            lockfiles: false,
        };
        config.apply_presets(DEFAULT_PRESETS);
        config
    }

    /// Replace `targets` and `extra_rules` with the union of these presets.
    ///
    /// Example: `apply_presets(&[Preset::Js])` is `node_modules` only.
    pub fn apply_presets(&mut self, presets: &[Preset]) {
        self.presets = presets.to_vec();
        let (targets, extra_rules) = presets::collect_rules(presets);
        self.kinds = targets
            .iter()
            .map(|name| (name.clone(), Kind::Dir))
            .collect();
        self.targets = targets;
        self.extra_rules = extra_rules;
    }

    /// Add lockfiles as file targets.
    ///
    /// Example: `--lockfiles` deletes `pnpm-lock.yaml` but not a folder named `yarn.lock`.
    pub fn include_lockfiles(&mut self) {
        self.lockfiles = true;
        for name in LOCKFILES {
            if !self.targets.iter().any(|existing| existing == name) {
                self.targets.push(name.to_string());
            }
            self.kinds.insert(name.to_string(), Kind::File);
        }
    }

    /// Target names with their kind, as an `O(1)` map for walk matching.
    ///
    /// Example: `target_set().get(OsStr::new("node_modules"))` is `Some(&Kind::Dir)`.
    pub fn target_set(&self) -> HashMap<OsString, Kind> {
        self.targets
            .iter()
            .map(|name| {
                let kind = self.kinds.get(name).copied().unwrap_or(Kind::Any);
                (OsString::from(name), kind)
            })
            .collect()
    }

    /// Ignore names as an `O(1)` set for walk matching.
    ///
    /// Example: `ignore_set().contains(OsStr::new("src"))`.
    pub fn ignore_set(&self) -> HashSet<OsString> {
        self.ignore.iter().map(OsString::from).collect()
    }

    /// Exact names from `targets` plus [`MatchRule::ExactName`] entries in `extra_rules`.
    ///
    /// Example: `targets` of `node_modules` plus `ExactName(".next")` both land in this set.
    pub fn exact_name_set(&self) -> HashMap<OsString, Kind> {
        let mut names = self.target_set();
        for rule in &self.extra_rules {
            if let MatchRule::ExactName(name) = rule {
                names.entry(OsString::from(*name)).or_insert(Kind::Dir);
            }
        }
        names
    }

    /// Path-aware rules (everything except [`MatchRule::ExactName`]).
    ///
    /// Example: `PathSuffix` / `NameInJsPackage` / `NameWithSibling` are checked
    /// only after the exact-name set misses.
    pub fn path_rules(&self) -> Vec<MatchRule> {
        self.extra_rules
            .iter()
            .copied()
            .filter(|rule| !matches!(rule, MatchRule::ExactName(_)))
            .collect()
    }

    /// Append names to ignore unless they are already listed.
    ///
    /// Example: `-i vendor` keeps `.git` / `src` and adds `vendor`.
    pub fn extend_ignore(&mut self, names: impl IntoIterator<Item = String>) {
        for name in names {
            if !self.ignore.contains(&name) {
                self.ignore.push(name);
            }
        }
    }
}

/// Split a comma-separated CLI list, trimming empty entries.
///
/// Example: `" node_modules , , dist "` → `["node_modules", "dist"]`.
pub fn parse_list(input: &str) -> Vec<String> {
    input
        .split(',')
        .filter_map(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_list_trims_and_skips_empty() {
        assert_eq!(
            parse_list(" node_modules , , dist "),
            vec!["node_modules", "dist"]
        );
    }

    #[test]
    fn default_config_uses_js_and_frontend() {
        let config = Config::new(".");
        assert!(config.targets.contains(&"node_modules".to_string()));
        assert!(config.targets.contains(&".next".to_string()));
        assert!(config.targets.contains(&".turbo".to_string()));
        assert!(!config.targets.contains(&".expo".to_string()));
        assert!(!config.ignore.contains(&".turbo".to_string()));
        assert!(
            config
                .extra_rules
                .contains(&MatchRule::NameInJsPackage("dist"))
        );
    }

    #[test]
    fn name_sets_are_hash_lookups() {
        let config = Config::new(".");
        assert_eq!(
            config.target_set().get(&OsString::from("node_modules")),
            Some(&Kind::Dir)
        );
        assert!(config.ignore_set().contains(&OsString::from("src")));
        assert!(!config.ignore_set().contains(&OsString::from(".turbo")));
    }
}
