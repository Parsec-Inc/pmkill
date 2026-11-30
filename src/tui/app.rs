use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::widgets::TableState;

use crate::constants::{PAGE, REFRESH_EVERY, STATUS_FOR};
use crate::groups::{self, Entry, Owners, SortBy, Target, View};
use crate::killer::{self, Outcome, Signal};
use crate::procs::{self, Process, Snapshot};
use crate::utils::{in_background, log};

/// Painel com o foco do teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    List,
    Details,
}

/// Tom da mensagem da barra de status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Ok,
    Bad,
}

/// Botão de um modal: o sinal que ele envia ou nenhum para cancelar.
pub struct Button {
    pub signal: Option<Signal>,
    pub key: char,
    pub label: &'static str,
}

/// Janela aberta por cima da tela.
pub enum Modal {
    Confirm { targets: Vec<Entry>, warnings: Vec<String> },
    Survivors { targets: Vec<Entry> },
    Help,
}

impl Modal {
    /// Botões do modal; o primeiro é o padrão do Enter.
    pub fn buttons(&self) -> &'static [Button] {
        match self {
            Modal::Confirm { .. } => &[
                Button { signal: Some(Signal::Term), key: 's', label: "encerrar (SIGTERM)" },
                Button { signal: Some(Signal::Kill), key: 'f', label: "forçar (SIGKILL)" },
                Button { signal: None, key: 'n', label: "cancelar" },
            ],
            Modal::Survivors { .. } => &[
                Button { signal: Some(Signal::Kill), key: 's', label: "forçar (SIGKILL)" },
                Button { signal: None, key: 'n', label: "deixar" },
            ],
            Modal::Help => &[],
        }
    }
}

/// Região clicável registrada no último desenho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Row(usize),
    Mark(usize),
    DetailRow(usize),
    Button(Option<Signal>),
    Backdrop,
}

/// Mensagem da barra de status.
pub struct Status {
    pub text: String,
    pub tone: Tone,
    at: Instant,
}

/// Estado da interface.
pub struct App {
    pub snapshot: Snapshot,
    pub entries: Vec<Entry>,
    pub detail: Vec<i32>,
    pub view: View,
    pub sort: SortBy,
    pub filter: String,
    pub filtering: bool,
    pub list: TableState,
    pub details: TableState,
    pub focus: Pane,
    pub marked: HashSet<String>,
    pub modal: Option<Modal>,
    pub status: Option<Status>,
    pub hits: Vec<(Rect, Hit)>,
    pub clock: Instant,
    pub killing: Option<Receiver<(Outcome, Signal, Vec<Entry>)>>,
    pub quit: bool,
    owners: Owners,
    loading: Option<Receiver<Snapshot>>,
    last_refresh: Instant,
    ancestors: HashSet<i32>,
}

impl App {
    /// Lê o sistema e monta a primeira lista.
    pub fn new(sort: SortBy) -> Self {
        Self::with_snapshot(procs::snapshot(), sort)
    }

    /// Monta a primeira lista a partir de uma leitura já feita.
    pub fn with_snapshot(snapshot: Snapshot, sort: SortBy) -> Self {
        let mut app = Self {
            owners: groups::owners(&snapshot),
            snapshot,
            entries: Vec::new(),
            detail: Vec::new(),
            view: View::Apps,
            sort,
            filter: String::new(),
            filtering: false,
            list: TableState::default().with_selected(0),
            details: TableState::default(),
            focus: Pane::List,
            marked: HashSet::new(),
            modal: None,
            status: None,
            hits: Vec::new(),
            clock: Instant::now(),
            killing: None,
            quit: false,
            loading: None,
            last_refresh: Instant::now(),
            ancestors: procs::ancestors(std::process::id() as i32),
        };
        app.rebuild();
        app
    }

    /// Diz se há algo animando na tela.
    pub fn animating(&self) -> bool {
        self.killing.is_some()
    }

    /// Item sob a seleção da lista.
    pub fn selected_entry(&self) -> Option<&Entry> {
        self.list.selected().and_then(|index| self.entries.get(index))
    }

    /// Processos do item selecionado, do maior para o menor.
    pub fn detail_processes(&self) -> impl Iterator<Item = &Process> {
        self.detail.iter().filter_map(|&pid| self.snapshot.process(pid))
    }

    /// Recolhe leituras e encerramentos prontos e agenda a próxima leitura.
    pub fn refresh(&mut self) {
        if let Some(snapshot) = self.loading.as_ref().and_then(|receiver| receiver.try_recv().ok()) {
            self.loading = None;
            self.owners = groups::owners(&snapshot);
            self.snapshot = snapshot;
            self.rebuild();
        }
        if let Some((outcome, signal, targets)) = self.killing.as_ref().and_then(|receiver| receiver.try_recv().ok()) {
            self.killing = None;
            self.finish_kill(outcome, signal, targets);
        }
        if self.loading.is_none() && self.last_refresh.elapsed() >= REFRESH_EVERY {
            self.reload();
        }
        if self.status.as_ref().is_some_and(|status| status.at.elapsed() >= STATUS_FOR) {
            self.status = None;
        }
    }

    /// Trata uma tecla.
    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if self.modal.is_some() {
            self.on_modal_key(key.code);
            return;
        }
        if self.filtering {
            self.on_filter_key(key.code);
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.modal = Some(Modal::Help),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => self.toggle_focus(),
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::PageDown => self.move_by(PAGE as isize),
            KeyCode::PageUp => self.move_by(-(PAGE as isize)),
            KeyCode::Home => self.move_by(isize::MIN),
            KeyCode::End => self.move_by(isize::MAX),
            KeyCode::Char(' ') => self.toggle_mark_and_advance(),
            KeyCode::Char('a') => self.toggle_all(),
            KeyCode::Esc => self.clear_selection(),
            KeyCode::Enter | KeyCode::Char('d') | KeyCode::Char('x') => self.ask_kill(),
            KeyCode::Char('g') => self.switch_view(),
            KeyCode::Char('o') => {
                self.sort = self.sort.next();
                self.rebuild();
            }
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Char('r') => self.reload(),
            _ => {}
        }
    }

    /// Trata um evento de mouse.
    pub fn on_mouse(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::ScrollDown if self.modal.is_none() => self.move_by(1),
            MouseEventKind::ScrollUp if self.modal.is_none() => self.move_by(-1),
            MouseEventKind::Down(MouseButton::Left) => {
                let at = Position::new(mouse.column, mouse.row);
                if let Some(hit) = self.hits.iter().rev().find(|(area, _)| area.contains(at)).map(|(_, hit)| *hit) {
                    self.on_hit(hit);
                }
            }
            _ => {}
        }
    }

    fn on_hit(&mut self, hit: Hit) {
        match hit {
            Hit::Row(index) => {
                self.focus = Pane::List;
                self.select(index);
            }
            Hit::Mark(index) => {
                self.focus = Pane::List;
                self.select(index);
                self.toggle_mark();
            }
            Hit::DetailRow(index) => {
                self.focus = Pane::Details;
                self.details.select(Some(index));
            }
            Hit::Button(signal) => self.choose(signal),
            Hit::Backdrop => self.modal = None,
        }
    }

    fn on_modal_key(&mut self, code: KeyCode) {
        let Some(modal) = &self.modal else { return };
        let buttons = modal.buttons();
        let pressed = match code {
            KeyCode::Esc => None,
            _ if buttons.is_empty() => None,
            KeyCode::Enter => buttons.first(),
            KeyCode::Char(c) => match buttons.iter().find(|button| button.key == c) {
                Some(button) => Some(button),
                None => return,
            },
            _ => return,
        };
        self.choose(pressed.and_then(|button| button.signal));
    }

    fn on_filter_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.filtering = false,
            KeyCode::Esc => {
                self.filtering = false;
                self.filter.clear();
            }
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c) => self.filter.push(c),
            _ => return,
        }
        self.rebuild();
    }

    fn choose(&mut self, signal: Option<Signal>) {
        let targets = match self.modal.take() {
            Some(Modal::Confirm { targets, .. } | Modal::Survivors { targets }) => targets,
            _ => return,
        };
        if let Some(signal) = signal {
            self.start_kill(targets, signal);
        }
    }

    fn ask_kill(&mut self) {
        if self.killing.is_some() {
            self.set_status("ainda encerrando o pedido anterior".to_string(), Tone::Info);
            return;
        }
        let targets = self.kill_targets();
        if targets.is_empty() {
            return;
        }
        let warnings = self.warnings_for(&targets);
        self.modal = Some(Modal::Confirm { targets, warnings });
    }

    fn kill_targets(&self) -> Vec<Entry> {
        if self.focus == Pane::Details {
            let pid = self.details.selected().and_then(|index| self.detail.get(index).copied());
            return pid.and_then(|pid| groups::single_process(&self.snapshot, &self.owners, pid)).into_iter().collect();
        }
        if self.marked.is_empty() {
            return self.selected_entry().cloned().into_iter().collect();
        }
        self.entries.iter().filter(|entry| self.marked.contains(&entry.key)).cloned().collect()
    }

    fn warnings_for(&self, targets: &[Entry]) -> Vec<String> {
        let mut warnings = Vec::new();
        let critical: Vec<&str> = targets.iter().filter(|entry| entry.critical).map(|entry| entry.title.as_str()).collect();
        if !critical.is_empty() {
            warnings.push(format!("faz parte do desktop ou do sistema: {}", critical.join(", ")));
        }
        if targets.iter().flat_map(|entry| &entry.pids).any(|pid| self.ancestors.contains(pid)) {
            warnings.push("inclui o terminal onde o pmkill está rodando".to_string());
        }
        if targets.iter().any(|entry| matches!(entry.target, Target::Docker(_))) {
            warnings.push("containers são parados pelo docker (stop ou kill)".to_string());
        }
        warnings
    }

    fn start_kill(&mut self, targets: Vec<Entry>, signal: Signal) {
        let names: Vec<&str> = targets.iter().map(|entry| entry.title.as_str()).collect();
        log(&format!("{} em {}", signal.label(), names.join(", ")));
        self.set_status(format!("enviando {} para {} item(ns)", signal.label(), targets.len()), Tone::Info);
        self.killing = Some(in_background(move || (killer::terminate(&targets, signal), signal, targets)));
    }

    fn finish_kill(&mut self, outcome: Outcome, signal: Signal, targets: Vec<Entry>) {
        let mut parts = vec![format!("{} processo(s) encerrado(s)", outcome.ended)];
        if !outcome.denied.is_empty() {
            parts.push(format!("sem permissão para {} (rode com sudo)", outcome.denied.len()));
        }
        if !outcome.failed_containers.is_empty() {
            parts.push(format!("falha no docker com {}", outcome.failed_containers.join(", ")));
        }
        let failed = !outcome.denied.is_empty() || !outcome.failed_containers.is_empty();
        let message = parts.join(" · ");
        log(&message);
        self.set_status(message, if failed { Tone::Bad } else { Tone::Ok });
        self.marked.clear();
        if !outcome.survivors.is_empty() && signal == Signal::Term {
            let survivors: Vec<Entry> = targets
                .into_iter()
                .filter_map(|mut entry| {
                    entry.pids.retain(|pid| outcome.survivors.contains(pid));
                    (!entry.pids.is_empty()).then_some(entry)
                })
                .collect();
            self.modal = Some(Modal::Survivors { targets: survivors });
        }
        self.reload();
    }

    fn reload(&mut self) {
        self.last_refresh = Instant::now();
        self.loading = Some(in_background(procs::snapshot));
    }

    fn rebuild(&mut self) {
        let selected_key = self.selected_entry().map(|entry| entry.key.clone());
        self.entries = groups::entries(&self.snapshot, &self.owners, self.view, self.sort, &self.filter);
        if !self.marked.is_empty() {
            let keys: HashSet<&String> = self.entries.iter().map(|entry| &entry.key).collect();
            self.marked.retain(|key| keys.contains(key));
        }
        let index = selected_key.and_then(|key| self.entries.iter().position(|entry| entry.key == key));
        self.select(index.or(self.list.selected()).unwrap_or(0));
    }

    fn select(&mut self, index: usize) {
        let selected = step(Some(index), 0, self.entries.len());
        let kept_pid = (selected == self.list.selected()).then(|| self.details.selected().and_then(|row| self.detail.get(row).copied())).flatten();
        self.list.select(selected);
        self.detail = self.selected_entry().map(|entry| entry.pids.clone()).unwrap_or_default();
        self.detail.sort_by_key(|&pid| std::cmp::Reverse(self.snapshot.process(pid).map_or(0, Process::total_kb)));
        let row = kept_pid.and_then(|pid| self.detail.iter().position(|&other| other == pid));
        self.details.select(row.or_else(|| (self.focus == Pane::Details && !self.detail.is_empty()).then_some(0)));
    }

    fn move_by(&mut self, delta: isize) {
        match self.focus {
            Pane::List => {
                if let Some(index) = step(self.list.selected(), delta, self.entries.len()) {
                    self.select(index);
                }
            }
            Pane::Details => self.details.select(step(self.details.selected(), delta, self.detail.len())),
        }
    }

    fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            Pane::List if !self.detail.is_empty() => {
                self.details.select(Some(self.details.selected().unwrap_or(0)));
                Pane::Details
            }
            _ => Pane::List,
        };
    }

    fn toggle_mark(&mut self) {
        let Some(key) = self.selected_entry().map(|entry| entry.key.clone()) else { return };
        if !self.marked.remove(&key) {
            self.marked.insert(key);
        }
    }

    fn toggle_mark_and_advance(&mut self) {
        if self.focus == Pane::List {
            self.toggle_mark();
            self.move_by(1);
        }
    }

    fn toggle_all(&mut self) {
        if self.marked.len() == self.entries.len() {
            self.marked.clear();
        } else {
            self.marked = self.entries.iter().map(|entry| entry.key.clone()).collect();
        }
    }

    fn clear_selection(&mut self) {
        self.marked.clear();
        self.focus = Pane::List;
        if !self.filter.is_empty() {
            self.filter.clear();
            self.rebuild();
        }
    }

    fn switch_view(&mut self) {
        self.view = self.view.toggled();
        self.marked.clear();
        self.focus = Pane::List;
        self.list.select(None);
        self.rebuild();
    }

    fn set_status(&mut self, text: String, tone: Tone) {
        self.status = Some(Status { text, tone, at: Instant::now() });
    }
}

/// Anda `delta` posições a partir de `current`, sem sair da lista.
fn step(current: Option<usize>, delta: isize, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(current.unwrap_or(0).saturating_add_signed(delta).min(last))
}
