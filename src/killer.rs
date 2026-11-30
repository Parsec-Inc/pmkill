use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::constants::{ALIVE_POLL, KILL_GRACE, TERM_GRACE};
use crate::groups::{Entry, Target};
use crate::procs::is_alive;

/// Sinal usado para encerrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

impl Signal {
    /// Nome exibido.
    pub fn label(self) -> &'static str {
        match self {
            Signal::Term => "SIGTERM",
            Signal::Kill => "SIGKILL",
        }
    }

    fn raw(self) -> i32 {
        match self {
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        }
    }

    fn docker_verb(self) -> &'static str {
        match self {
            Signal::Term => "stop",
            Signal::Kill => "kill",
        }
    }

    fn grace(self) -> Duration {
        match self {
            Signal::Term => TERM_GRACE,
            Signal::Kill => KILL_GRACE,
        }
    }
}

/// Resultado de um pedido de encerramento.
#[derive(Debug, Default)]
pub struct Outcome {
    pub ended: usize,
    pub denied: Vec<i32>,
    pub survivors: Vec<i32>,
    pub failed_containers: Vec<String>,
}

enum Sent {
    Delivered,
    Denied,
    Gone,
}

/// Encerra os itens e espera a saída antes de responder.
pub fn terminate(entries: &[Entry], signal: Signal) -> Outcome {
    let mut outcome = Outcome::default();
    let mut pids = Vec::new();
    let mut containers = Vec::new();
    for entry in entries {
        match &entry.target {
            Target::Docker(id) => containers.push((id.as_str(), entry.pids.len())),
            Target::Pids => pids.extend(&entry.pids),
        }
    }
    if !containers.is_empty() {
        if docker(signal, containers.iter().map(|(id, _)| *id)) {
            outcome.ended += containers.iter().map(|(_, count)| count).sum::<usize>();
        } else {
            outcome.failed_containers = containers.iter().map(|(id, _)| id.chars().take(12).collect()).collect();
        }
    }
    pids.sort_unstable();
    pids.dedup();
    let mut delivered = Vec::new();
    for pid in pids {
        match send(pid, signal) {
            Sent::Delivered => delivered.push(pid),
            Sent::Denied => outcome.denied.push(pid),
            Sent::Gone => {}
        }
    }
    outcome.survivors = wait_for_exit(&delivered, signal.grace());
    outcome.ended += delivered.len() - outcome.survivors.len();
    outcome
}

fn send(pid: i32, signal: Signal) -> Sent {
    if unsafe { libc::kill(pid, signal.raw()) } == 0 {
        return Sent::Delivered;
    }
    match std::io::Error::last_os_error().raw_os_error() {
        Some(libc::EPERM) => Sent::Denied,
        _ => Sent::Gone,
    }
}

fn wait_for_exit(pids: &[i32], grace: Duration) -> Vec<i32> {
    let deadline = Instant::now() + grace;
    let mut alive = pids.to_vec();
    loop {
        alive.retain(|&pid| is_alive(pid));
        if alive.is_empty() || Instant::now() >= deadline {
            return alive;
        }
        std::thread::sleep(ALIVE_POLL);
    }
}

fn docker<'a>(signal: Signal, ids: impl Iterator<Item = &'a str>) -> bool {
    Command::new("docker")
        .arg(signal.docker_verb())
        .args(ids)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use std::process::Child;

    use super::*;

    fn spawn(script: &str) -> Child {
        Command::new("sh").args(["-c", script]).spawn().expect("processo de teste")
    }

    fn entry_for(children: &[&Child]) -> Entry {
        Entry {
            key: "teste".into(),
            title: "teste".into(),
            app: String::new(),
            user: String::new(),
            summary: String::new(),
            pids: children.iter().map(|child| child.id() as i32).collect(),
            target: Target::Pids,
            critical: false,
            rss_kb: 0,
            swap_kb: 0,
        }
    }

    #[test]
    fn ends_several_processes_at_once() {
        let mut first = spawn("exec sleep 30");
        let mut second = spawn("exec sleep 30");
        let outcome = terminate(&[entry_for(&[&first, &second])], Signal::Term);
        assert_eq!(outcome.ended, 2);
        assert!(outcome.survivors.is_empty());
        let _ = first.wait();
        let _ = second.wait();
    }

    #[test]
    fn reports_who_ignored_sigterm_and_forces() {
        let mut stubborn = spawn("trap '' TERM; exec sleep 30");
        std::thread::sleep(ALIVE_POLL);
        let entry = entry_for(&[&stubborn]);
        let outcome = terminate(std::slice::from_ref(&entry), Signal::Term);
        assert_eq!(outcome.survivors, entry.pids);
        let forced = terminate(&[entry], Signal::Kill);
        assert_eq!(forced.ended, 1);
        let _ = stubborn.wait();
    }
}
