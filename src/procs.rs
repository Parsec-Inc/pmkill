use std::collections::{HashMap, HashSet};
use std::fs;
use std::process::Command;

use crate::constants::DOCKER_LIST_TIMEOUT;
use crate::utils::leading_number;

/// Processo vivo com o uso de memória.
#[derive(Debug, Clone, Default)]
pub struct Process {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub name: String,
    pub cmdline: String,
    pub rss_kb: u64,
    pub swap_kb: u64,
    pub cgroup: String,
}

impl Process {
    /// RAM mais swap.
    pub fn total_kb(&self) -> u64 {
        self.rss_kb + self.swap_kb
    }

    /// Linha de comando ou, sem ela, o nome.
    pub fn command(&self) -> &str {
        if self.cmdline.is_empty() { &self.name } else { &self.cmdline }
    }
}

/// Totais de RAM e swap da máquina.
#[derive(Debug, Clone, Copy, Default)]
pub struct Memory {
    pub total_kb: u64,
    pub available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

impl Memory {
    /// RAM em uso.
    pub fn used_kb(&self) -> u64 {
        self.total_kb.saturating_sub(self.available_kb)
    }

    /// Swap em uso.
    pub fn swap_used_kb(&self) -> u64 {
        self.swap_total_kb.saturating_sub(self.swap_free_kb)
    }
}

/// Foto do sistema num instante.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub processes: Vec<Process>,
    pub users: HashMap<u32, String>,
    pub containers: HashMap<String, String>,
    pub memory: Memory,
    index: HashMap<i32, usize>,
}

impl Snapshot {
    /// Foto com os processos dados, indexada por pid.
    pub fn with_processes(processes: Vec<Process>) -> Self {
        let index = processes.iter().enumerate().map(|(position, process)| (process.pid, position)).collect();
        Self { processes, index, ..Self::default() }
    }

    /// Nome do usuário ou, sem ele, o uid.
    pub fn user_name(&self, uid: u32) -> String {
        self.users.get(&uid).cloned().unwrap_or_else(|| uid.to_string())
    }

    /// Processo pelo pid.
    pub fn process(&self, pid: i32) -> Option<&Process> {
        self.index.get(&pid).map(|&position| &self.processes[position])
    }
}

/// Lê os processos que usam memória, os usuários, os containers e os totais.
pub fn snapshot() -> Snapshot {
    let own = std::process::id() as i32;
    let processes: Vec<Process> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
        .filter(|&pid| pid != own)
        .filter_map(read_process)
        .collect();
    let containers = if processes.iter().any(|process| process.cgroup.contains("/docker-")) { read_containers() } else { HashMap::new() };
    Snapshot {
        users: read_users(),
        containers,
        memory: read_memory(),
        ..Snapshot::with_processes(processes)
    }
}

/// Diz se o processo ainda existe e não é zumbi.
pub fn is_alive(pid: i32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| stat.rsplit_once(')').and_then(|(_, rest)| rest.trim_start().chars().next()))
        .is_some_and(|state| state != 'Z' && state != 'X')
}

/// Pids de todos os ancestrais de um processo.
pub fn ancestors(pid: i32) -> HashSet<i32> {
    let mut found = HashSet::new();
    let mut current = read_status(pid).map_or(0, |process| process.ppid);
    while current > 1 && found.insert(current) {
        current = read_status(current).map_or(0, |process| process.ppid);
    }
    found
}

fn read_process(pid: i32) -> Option<Process> {
    let mut process = read_status(pid)?;
    if process.total_kb() == 0 {
        return None;
    }
    process.cgroup = fs::read_to_string(format!("/proc/{pid}/cgroup"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .unwrap_or_default()
        .to_string();
    process.cmdline = fs::read(format!("/proc/{pid}/cmdline"))
        .map(|bytes| String::from_utf8_lossy(&bytes).replace('\0', " ").trim().to_string())
        .unwrap_or_default();
    Some(process)
}

fn read_status(pid: i32) -> Option<Process> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let mut process = Process { pid, ..Process::default() };
    for (key, value) in status.lines().filter_map(|line| line.split_once(':')) {
        match key {
            "Name" => process.name = value.trim().to_string(),
            "PPid" => process.ppid = leading_number(value),
            "Uid" => process.uid = leading_number(value),
            "VmRSS" => process.rss_kb = leading_number(value),
            "VmSwap" => process.swap_kb = leading_number(value),
            _ => {}
        }
    }
    Some(process)
}

fn read_users() -> HashMap<u32, String> {
    fs::read_to_string("/etc/passwd")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let uid = fields.nth(1)?.parse().ok()?;
            Some((uid, name.to_string()))
        })
        .collect()
}

fn read_containers() -> HashMap<String, String> {
    let output = Command::new("timeout")
        .args([DOCKER_LIST_TIMEOUT, "docker", "ps", "--no-trunc", "--format", "{{.ID}} {{.Names}}"])
        .output();
    let Ok(output) = output else { return HashMap::new() };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(id, name)| (id.to_string(), name.to_string()))
        .collect()
}

fn read_memory() -> Memory {
    let mut memory = Memory::default();
    for (key, value) in fs::read_to_string("/proc/meminfo").unwrap_or_default().lines().filter_map(|line| line.split_once(':')) {
        match key {
            "MemTotal" => memory.total_kb = leading_number(value),
            "MemAvailable" => memory.available_kb = leading_number(value),
            "SwapTotal" => memory.swap_total_kb = leading_number(value),
            "SwapFree" => memory.swap_free_kb = leading_number(value),
            _ => {}
        }
    }
    memory
}
