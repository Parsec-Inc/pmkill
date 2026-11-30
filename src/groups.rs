use std::collections::HashMap;

use clap::ValueEnum;

use crate::constants::{GENERIC_FLATPAK_SUFFIXES, SUMMARY_NAMES};
use crate::procs::{Process, Snapshot};

/// Como um item é encerrado.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    Pids,
    Docker(String),
}

/// Aplicação dona de um processo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub label: String,
    pub target: Target,
    pub critical: bool,
}

/// O que cada linha da lista representa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Apps,
    Processes,
}

impl View {
    /// A outra visão.
    pub fn toggled(self) -> Self {
        match self {
            View::Apps => View::Processes,
            View::Processes => View::Apps,
        }
    }

    /// Nome exibido.
    pub fn label(self) -> &'static str {
        match self {
            View::Apps => "aplicações",
            View::Processes => "processos",
        }
    }
}

/// Ordem da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortBy {
    Total,
    Ram,
    Swap,
}

impl SortBy {
    /// A próxima ordem do ciclo.
    pub fn next(self) -> Self {
        match self {
            SortBy::Total => SortBy::Ram,
            SortBy::Ram => SortBy::Swap,
            SortBy::Swap => SortBy::Total,
        }
    }

    /// Nome exibido.
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Total => "total",
            SortBy::Ram => "RAM",
            SortBy::Swap => "swap",
        }
    }
}

/// Linha da lista: uma aplicação ou um processo.
#[derive(Debug, Clone)]
pub struct Entry {
    pub key: String,
    pub title: String,
    pub app: String,
    pub user: String,
    pub summary: String,
    pub pids: Vec<i32>,
    pub target: Target,
    pub critical: bool,
    pub rss_kb: u64,
    pub swap_kb: u64,
}

impl Entry {
    /// RAM mais swap.
    pub fn total_kb(&self) -> u64 {
        self.rss_kb + self.swap_kb
    }

    fn sort_value(&self, sort: SortBy) -> u64 {
        match sort {
            SortBy::Total => self.total_kb(),
            SortBy::Ram => self.rss_kb,
            SortBy::Swap => self.swap_kb,
        }
    }

    fn matches(&self, needle: &str) -> bool {
        [&self.title, &self.app, &self.summary].iter().any(|field| field.to_lowercase().contains(needle))
    }
}

/// Dono de cada processo, por pid.
pub type Owners = HashMap<i32, Owner>;

/// Linhas da visão pedida, filtradas e ordenadas.
pub fn entries(snapshot: &Snapshot, owners: &Owners, view: View, sort: SortBy, filter: &str) -> Vec<Entry> {
    let mut rows = match view {
        View::Apps => app_entries(snapshot, owners),
        View::Processes => snapshot.processes.iter().map(|process| process_entry(snapshot, process, &owners[&process.pid])).collect(),
    };
    if !filter.is_empty() {
        let needle = filter.to_lowercase();
        rows.retain(|entry| entry.matches(&needle));
    }
    rows.sort_by(|a, b| b.sort_value(sort).cmp(&a.sort_value(sort)).then_with(|| a.title.cmp(&b.title)));
    rows
}

/// Linha de um único processo, para encerrá-lo sozinho.
pub fn single_process(snapshot: &Snapshot, owners: &Owners, pid: i32) -> Option<Entry> {
    Some(process_entry(snapshot, snapshot.process(pid)?, owners.get(&pid)?))
}

/// Aplicação dona de cada processo, subindo ao pai quando ele escapou para a sessão.
pub fn owners(snapshot: &Snapshot) -> Owners {
    snapshot
        .processes
        .iter()
        .map(|process| {
            let source = if is_session(&process.cgroup) { user_ancestor(process, snapshot).unwrap_or(process) } else { process };
            (process.pid, classify(&source.cgroup, &source.name, &snapshot.containers))
        })
        .collect()
}

/// Dono de um processo a partir do cgroup.
pub fn classify(cgroup: &str, name: &str, containers: &HashMap<String, String>) -> Owner {
    let leaf = cgroup.rsplit('/').next().unwrap_or_default();
    if let Some(id) = leaf.strip_prefix("docker-").and_then(|rest| rest.strip_suffix(".scope")) {
        let label = containers.get(id).cloned().unwrap_or_else(|| id.chars().take(12).collect());
        return Owner { label: format!("docker: {label}"), target: Target::Docker(id.to_string()), critical: false };
    }
    let label = if let Some(id) = scope_name(leaf, "app-flatpak-") {
        flatpak_label(id)
    } else if let Some(unit) = scope_name(leaf, "app-") {
        unescape(unit.strip_prefix("Hyprland-").or_else(|| unit.strip_prefix("hyprland-")).unwrap_or(unit))
    } else if let Some(tab) = kitty_tab(leaf) {
        format!("terminal #{tab}")
    } else if let Some(service) = leaf.strip_suffix(".service").filter(|_| !leaf.starts_with("user@")) {
        format!("serviço: {}", unescape(service))
    } else {
        name.to_string()
    };
    Owner { label, target: Target::Pids, critical: !is_user_app(cgroup) }
}

fn app_entries(snapshot: &Snapshot, owners: &Owners) -> Vec<Entry> {
    let mut groups: HashMap<&str, (Vec<&Process>, &Owner)> = HashMap::new();
    for process in &snapshot.processes {
        let owner = &owners[&process.pid];
        groups.entry(owner.label.as_str()).or_insert_with(|| (Vec::new(), owner)).0.push(process);
    }
    groups
        .into_iter()
        .map(|(label, (members, owner))| Entry {
            key: format!("app:{label}"),
            title: label.to_string(),
            app: label.to_string(),
            user: String::new(),
            summary: summary(&members),
            pids: members.iter().map(|process| process.pid).collect(),
            target: owner.target.clone(),
            critical: members.iter().any(|process| owners[&process.pid].critical),
            rss_kb: members.iter().map(|process| process.rss_kb).sum(),
            swap_kb: members.iter().map(|process| process.swap_kb).sum(),
        })
        .collect()
}

fn process_entry(snapshot: &Snapshot, process: &Process, owner: &Owner) -> Entry {
    Entry {
        key: format!("pid:{}", process.pid),
        title: process.name.clone(),
        app: owner.label.clone(),
        user: snapshot.user_name(process.uid),
        summary: process.command().to_string(),
        pids: vec![process.pid],
        target: Target::Pids,
        critical: owner.critical,
        rss_kb: process.rss_kb,
        swap_kb: process.swap_kb,
    }
}

fn summary(members: &[&Process]) -> String {
    let mut by_name: HashMap<&str, u64> = HashMap::new();
    for process in members {
        *by_name.entry(process.name.as_str()).or_default() += process.total_kb();
    }
    let mut names: Vec<(&str, u64)> = by_name.into_iter().collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    names.into_iter().take(SUMMARY_NAMES).map(|(name, _)| name).collect::<Vec<_>>().join(", ")
}

fn user_ancestor<'a>(process: &'a Process, snapshot: &'a Snapshot) -> Option<&'a Process> {
    let mut current = process;
    for _ in 0..snapshot.processes.len() {
        let parent = snapshot.process(current.ppid).filter(|parent| parent.pid > 1)?;
        if is_user_app(&parent.cgroup) {
            return Some(parent);
        }
        current = parent;
    }
    None
}

fn is_session(cgroup: &str) -> bool {
    cgroup.rsplit('/').next().is_some_and(|leaf| leaf.starts_with("session-") && leaf.ends_with(".scope"))
}

fn is_user_app(cgroup: &str) -> bool {
    cgroup.split_once("/user@").is_some_and(|(_, rest)| rest.split_once(".service/").is_some_and(|(_, inner)| !inner.is_empty() && inner != "init.scope"))
}

fn scope_name<'a>(leaf: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = leaf.strip_prefix(prefix)?.strip_suffix(".scope")?;
    Some(match rest.rsplit_once('-') {
        Some((name, id)) if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => name,
        _ => rest,
    })
}

fn flatpak_label(id: &str) -> String {
    let parts: Vec<&str> = id.split('.').collect();
    let last = parts.last().copied().unwrap_or(id);
    let name = match parts.len() {
        2.. if GENERIC_FLATPAK_SUFFIXES.contains(&last.to_lowercase().as_str()) => parts[parts.len() - 2],
        _ => last,
    };
    unescape(name).to_lowercase()
}

fn kitty_tab(leaf: &str) -> Option<&str> {
    leaf.strip_prefix("kitty-")?.strip_suffix(".scope")?.rsplit_once('-').map(|(_, tab)| tab)
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\\x") {
        out.push_str(&rest[..at]);
        let code = rest.get(at + 2..at + 4).and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) => {
                out.push(byte as char);
                rest = &rest[at + 4..];
            }
            None => {
                out.push_str("\\x");
                rest = &rest[at + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "/user.slice/user-1000.slice/user@1000.service";

    fn owner(cgroup: &str, name: &str) -> Owner {
        let containers = HashMap::from([("abc123".to_string(), "redis".to_string())]);
        classify(cgroup, name, &containers)
    }

    fn process(pid: i32, ppid: i32, name: &str, cgroup: &str, rss_kb: u64) -> Process {
        Process { pid, ppid, name: name.into(), cgroup: cgroup.into(), rss_kb, ..Process::default() }
    }

    #[test]
    fn names_flatpak_apps() {
        let zen = owner(&format!("{USER}/app.slice/app-flatpak-app.zen_browser.zen-2013921153.scope"), "x");
        assert_eq!(zen.label, "zen");
        assert!(!zen.critical);
        let spotify = owner(&format!("{USER}/app.slice/app-flatpak-com.spotify.Client-22.scope"), "x");
        assert_eq!(spotify.label, "spotify");
    }

    #[test]
    fn names_launched_apps_terminals_and_services() {
        assert_eq!(owner(&format!("{USER}/app.slice/app-beekeeper\\x2dstudio-7963.scope"), "x").label, "beekeeper-studio");
        assert_eq!(owner(&format!("{USER}/app.slice/app-Hyprland-firefox-12.scope"), "x").label, "firefox");
        assert_eq!(owner(&format!("{USER}/kitty-8494-12.scope"), "x").label, "terminal #12");
        assert_eq!(owner(&format!("{USER}/app.slice/pipewire.service"), "x").label, "serviço: pipewire");
    }

    #[test]
    fn marks_desktop_and_system_as_critical() {
        let session = owner("/user.slice/user-1000.slice/session-4.scope", "Hyprland");
        assert_eq!(session.label, "Hyprland");
        assert!(session.critical);
        assert!(owner("/system.slice/gdm.service", "gdm").critical);
        assert!(owner(&format!("{USER}/init.scope"), "systemd").critical);
    }

    #[test]
    fn stops_docker_by_container() {
        let redis = owner("/system.slice/docker-abc123.scope", "redis-server");
        assert_eq!(redis.label, "docker: redis");
        assert_eq!(redis.target, Target::Docker("abc123".into()));
    }

    #[test]
    fn groups_escaped_children_with_their_app() {
        let app = format!("{USER}/app.slice/app-beekeeper\\x2dstudio-7963.scope");
        let session = "/user.slice/user-1000.slice/session-4.scope";
        let snapshot = Snapshot::with_processes(vec![
            process(10, 1, "beekeeper", &app, 2048),
            process(11, 10, "zygote", session, 1024),
            process(12, 11, "renderer", session, 1024),
            process(20, 1, "Hyprland", session, 4096),
        ]);
        let rows = entries(&snapshot, &owners(&snapshot), View::Apps, SortBy::Total, "");
        let beekeeper = rows.iter().find(|row| row.title == "beekeeper-studio").expect("grupo do beekeeper");
        assert_eq!(beekeeper.pids.len(), 3);
        assert_eq!(beekeeper.total_kb(), 4096);
        assert!(rows.iter().any(|row| row.title == "Hyprland" && row.critical));
    }

    #[test]
    fn filters_and_sorts() {
        let snapshot = Snapshot::with_processes(vec![Process { swap_kb: 900, ..process(1, 0, "small", "", 10) }, process(2, 0, "big", "", 500)]);
        let owners = owners(&snapshot);
        let by_ram: Vec<String> = entries(&snapshot, &owners, View::Processes, SortBy::Ram, "").into_iter().map(|row| row.title).collect();
        assert_eq!(by_ram, ["big", "small"]);
        let by_swap: Vec<String> = entries(&snapshot, &owners, View::Processes, SortBy::Swap, "").into_iter().map(|row| row.title).collect();
        assert_eq!(by_swap, ["small", "big"]);
        assert_eq!(entries(&snapshot, &owners, View::Processes, SortBy::Total, "BI").len(), 1);
    }
}
