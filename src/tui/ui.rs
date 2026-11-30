use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Cell, Clear, LineGauge, Paragraph, Row, Table, Wrap};

use super::app::{App, Hit, Modal, Pane, Tone};
use crate::constants::{
    ACCENT, APP_NAME, APP_WIDTH, BAD, CONFIRM_LIST_MAX, COUNT_WIDTH, DETAIL_MIN_WIDTH, GAUGE_BAD, GAUGE_WARN, HEADER_HEIGHT,
    HEAVY_KB, HELP, HUGE_KB, LIST_PERCENT, MARK_WIDTH, MUTED, NAME_WIDTH, OK, OWNER_WIDTH, PID_WIDTH, SELECTED_BG, SIZE_WIDTH,
    SPINNER, SPINNER_STEP, USER_WIDTH, WARN,
};
use crate::groups::{Entry, SortBy, View};
use crate::killer::Signal;
use crate::utils::human_kb;

/// Desenha a tela inteira e registra as regiões clicáveis.
pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let full = frame.area();
    let [header, body, footer] =
        Layout::vertical([Constraint::Length(HEADER_HEIGHT), Constraint::Min(0), Constraint::Length(1)]).areas(full);
    let [list, details] = Layout::vertical([Constraint::Percentage(LIST_PERCENT), Constraint::Min(0)]).areas(body);
    draw_header(frame, header, app);
    draw_list(frame, list, app);
    draw_details(frame, details, app);
    draw_footer(frame, footer, app);

    if app.modal.is_some() {
        app.hits.clear();
        app.hits.push((full, Hit::Backdrop));
        frame.buffer_mut().set_style(full, Style::new().add_modifier(Modifier::DIM));
        draw_modal(frame, full, app);
    }
}

fn pane_block(title: String, focused: bool) -> Block<'static> {
    let color = if focused { ACCENT } else { MUTED };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Span::styled(format!(" {title} "), Style::new().fg(color).bold()))
        .border_style(Style::new().fg(color))
}

fn severity<T: PartialOrd>(value: T, warn: T, bad: T, calm: Color) -> Color {
    if value >= bad {
        BAD
    } else if value >= warn {
        WARN
    } else {
        calm
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let block = pane_block(APP_NAME.to_string(), false);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let memory = app.snapshot.memory;
    let [ram, swap] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(gauge("RAM ", memory.used_kb(), memory.total_kb), ram);
    frame.render_widget(gauge("swap", memory.swap_used_kb(), memory.swap_total_kb), swap);
}

fn gauge(label: &str, used: u64, total: u64) -> LineGauge<'static> {
    let ratio = if total == 0 { 0.0 } else { (used as f64 / total as f64).clamp(0.0, 1.0) };
    LineGauge::default()
        .ratio(ratio)
        .label(format!("{label} {:>8} / {:<8}", human_kb(used), human_kb(total)))
        .filled_style(Style::new().fg(severity(ratio, GAUGE_WARN, GAUGE_BAD, OK)))
        .unfilled_style(Style::new().fg(MUTED))
}

fn size_cell(kb: u64, highlighted: bool) -> Cell<'static> {
    let style = Style::new().fg(severity(kb, HEAVY_KB, HUGE_KB, Color::Reset));
    let style = if highlighted { style.bold() } else { style };
    Cell::from(Line::from(Span::styled(human_kb(kb), style)).alignment(Alignment::Right))
}

fn header_cell(text: &'static str, sorted: bool, alignment: Alignment) -> Cell<'static> {
    let color = if sorted { ACCENT } else { MUTED };
    let text = if sorted { format!("{text} ▼") } else { text.to_string() };
    Cell::from(Line::from(Span::styled(text, Style::new().fg(color).bold())).alignment(alignment))
}

fn label(text: &'static str) -> Cell<'static> {
    header_cell(text, false, Alignment::Left)
}

fn size_headers(sort: Option<SortBy>, with_total: bool) -> Vec<(Cell<'static>, Constraint)> {
    let columns = [("RAM", SortBy::Ram), ("SWAP", SortBy::Swap), ("TOTAL", SortBy::Total)];
    columns
        .into_iter()
        .filter(|&(_, by)| with_total || by != SortBy::Total)
        .map(|(text, by)| (header_cell(text, sort == Some(by), Alignment::Right), Constraint::Length(SIZE_WIDTH)))
        .collect()
}

fn list_columns(view: View, sort: SortBy) -> (Vec<Cell<'static>>, Vec<Constraint>) {
    let lead = match view {
        View::Apps => vec![
            (Cell::from(""), Constraint::Length(MARK_WIDTH)),
            (label("APLICAÇÃO"), Constraint::Length(APP_WIDTH as u16)),
            (header_cell("PROCS", false, Alignment::Right), Constraint::Length(COUNT_WIDTH)),
        ],
        View::Processes => vec![
            (Cell::from(""), Constraint::Length(MARK_WIDTH)),
            (label("PID"), Constraint::Length(PID_WIDTH)),
            (label("USUÁRIO"), Constraint::Length(USER_WIDTH)),
            (label("PROCESSO"), Constraint::Length(NAME_WIDTH)),
            (label("APLICAÇÃO"), Constraint::Length(OWNER_WIDTH)),
        ],
    };
    let tail = match view {
        View::Apps => "PRINCIPAIS PROCESSOS",
        View::Processes => "COMANDO",
    };
    lead.into_iter()
        .chain(size_headers(Some(sort), true))
        .chain([(label(tail), Constraint::Min(DETAIL_MIN_WIDTH))])
        .unzip()
}

fn entry_row(entry: &Entry, view: View, sort: SortBy, marked: bool) -> Row<'static> {
    let mark = if marked { Span::styled(" ●", Style::new().fg(OK).bold()) } else { Span::styled(" ○", Style::new().fg(MUTED)) };
    let title = Span::styled(entry.title.clone(), if entry.critical { Style::new().fg(WARN).bold() } else { Style::new().bold() });
    let mut cells = vec![Cell::from(mark)];
    match view {
        View::Apps => cells.extend([Cell::from(title), Cell::from(Line::from(entry.pids.len().to_string()).alignment(Alignment::Right))]),
        View::Processes => cells.extend([
            Cell::from(entry.pids.first().map(i32::to_string).unwrap_or_default()),
            Cell::from(Span::styled(entry.user.clone(), Style::new().fg(MUTED))),
            Cell::from(title),
            Cell::from(Span::styled(entry.app.clone(), Style::new().fg(ACCENT))),
        ]),
    }
    cells.extend([
        size_cell(entry.rss_kb, sort == SortBy::Ram),
        size_cell(entry.swap_kb, sort == SortBy::Swap),
        size_cell(entry.total_kb(), sort == SortBy::Total),
        Cell::from(Span::styled(entry.summary.clone(), Style::new().fg(MUTED))),
    ]);
    Row::new(cells)
}

fn row_rects(inner: Rect, offset: usize, count: usize) -> impl Iterator<Item = (usize, Rect)> {
    (0..inner.height.saturating_sub(1))
        .map(move |line| (offset + line as usize, Rect { y: inner.y + 1 + line, height: 1, ..inner }))
        .take_while(move |(index, _)| *index < count)
}

fn draw_list(frame: &mut Frame, area: Rect, app: &mut App) {
    let mut title = format!("{} ({}) · ordem: {}", app.view.label(), app.entries.len(), app.sort.label());
    if !app.filter.is_empty() {
        title.push_str(&format!(" · filtro: {}", app.filter));
    }
    if !app.marked.is_empty() {
        title.push_str(&format!(" · {} marcado(s)", app.marked.len()));
    }
    let block = pane_block(title, app.focus == Pane::List);
    let inner = block.inner(area);
    let (head, widths) = list_columns(app.view, app.sort);
    let rows: Vec<Row> = app.entries.iter().map(|entry| entry_row(entry, app.view, app.sort, app.marked.contains(&entry.key))).collect();
    let table = Table::new(rows, widths).header(Row::new(head)).block(block).row_highlight_style(Style::new().bg(SELECTED_BG));
    frame.render_stateful_widget(table, area, &mut app.list);

    for (index, row) in row_rects(inner, app.list.offset(), app.entries.len()) {
        app.hits.push((row, Hit::Row(index)));
        app.hits.push((Rect { width: MARK_WIDTH, ..row }, Hit::Mark(index)));
    }
}

fn draw_details(frame: &mut Frame, area: Rect, app: &mut App) {
    let title = app.selected_entry().map_or_else(|| "processos".to_string(), |entry| format!("processos de {}", entry.title));
    let block = pane_block(title, app.focus == Pane::Details);
    let inner = block.inner(area);
    let rows: Vec<Row> = app
        .detail_processes()
        .map(|process| {
            Row::new(vec![
                Cell::from(process.pid.to_string()),
                Cell::from(Span::styled(app.snapshot.user_name(process.uid), Style::new().fg(MUTED))),
                Cell::from(Span::styled(process.name.clone(), Style::new().bold())),
                size_cell(process.rss_kb, false),
                size_cell(process.swap_kb, false),
                Cell::from(Span::styled(process.command().to_string(), Style::new().fg(MUTED))),
            ])
        })
        .collect();
    let (head, widths): (Vec<Cell>, Vec<Constraint>) = [
        (label("PID"), Constraint::Length(PID_WIDTH)),
        (label("USUÁRIO"), Constraint::Length(USER_WIDTH)),
        (label("PROCESSO"), Constraint::Length(NAME_WIDTH)),
    ]
    .into_iter()
    .chain(size_headers(None, false))
    .chain([(label("COMANDO"), Constraint::Min(DETAIL_MIN_WIDTH))])
    .unzip();
    let highlight = if app.focus == Pane::Details { Style::new().bg(SELECTED_BG) } else { Style::new() };
    let table = Table::new(rows, widths).header(Row::new(head)).block(block).row_highlight_style(highlight);
    frame.render_stateful_widget(table, area, &mut app.details);

    for (index, row) in row_rects(inner, app.details.offset(), app.detail.len()) {
        app.hits.push((row, Hit::DetailRow(index)));
    }
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let line = if app.filtering {
        Line::from(vec![
            Span::styled(" filtro: ", Style::new().fg(ACCENT).bold()),
            Span::raw(app.filter.clone()),
            Span::styled("▏", Style::new().fg(ACCENT)),
        ])
    } else if let Some(status) = &app.status {
        let color = match status.tone {
            Tone::Info => ACCENT,
            Tone::Ok => OK,
            Tone::Bad => BAD,
        };
        let spinner = if app.killing.is_some() { format!("{} ", spinner_frame(app)) } else { String::new() };
        Line::from(Span::styled(format!(" {spinner}{}", status.text), Style::new().fg(color)))
    } else {
        let action = if app.focus == Pane::Details { "encerra o processo" } else { "encerra" };
        Line::from(Span::styled(
            format!(
                " espaço marca · a todos · Enter {action} · g {} · o ordem · / filtro · Tab painel · ? ajuda · q sai",
                app.view.toggled().label()
            ),
            Style::new().fg(MUTED),
        ))
    };
    frame.render_widget(Paragraph::new(line), area);
}

fn spinner_frame(app: &App) -> &'static str {
    let step = (app.clock.elapsed().as_millis() / SPINNER_STEP.as_millis()) as usize;
    SPINNER[step % SPINNER.len()]
}

fn draw_modal(frame: &mut Frame, full: Rect, app: &mut App) {
    let App { modal, hits, .. } = app;
    let Some(modal) = modal.as_ref() else { return };
    let (title, lines) = match modal {
        Modal::Help => {
            let area = centered(full, 90, HELP.len() as u16 + 2);
            frame.render_widget(Clear, area);
            let lines: Vec<Line> = HELP.iter().map(|text| Line::from(*text)).collect();
            frame.render_widget(Paragraph::new(lines).block(pane_block("ajuda".to_string(), true)), area);
            return;
        }
        Modal::Confirm { targets, warnings } => {
            let mut lines = target_lines(targets);
            lines.push(Line::from(""));
            lines.extend(warnings.iter().map(|text| Line::from(Span::styled(format!("⚠ {text}"), Style::new().fg(WARN)))));
            ("encerrar?", lines)
        }
        Modal::Survivors { targets } => {
            let mut lines = vec![Line::from(Span::styled("Ainda vivos depois do SIGTERM:", Style::new().fg(WARN).bold()))];
            lines.extend(target_lines(targets));
            ("ignoraram o SIGTERM", lines)
        }
    };

    let area = centered(full, 72, lines.len() as u16 + 4);
    frame.render_widget(Clear, area);
    let block = pane_block(title.to_string(), true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [text, _, bar] = Layout::vertical([Constraint::Min(0), Constraint::Length(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), text);
    let mut x = bar.x + 1;
    for button in modal.buttons() {
        let text = format!("[{}] {}", button.key, button.label);
        let width = text.chars().count() as u16;
        let color = match button.signal {
            Some(Signal::Term) => ACCENT,
            Some(Signal::Kill) => BAD,
            None => MUTED,
        };
        let area = Rect { x, width: width.min(bar.right().saturating_sub(x)), ..bar };
        frame.render_widget(Paragraph::new(Span::styled(text, Style::new().fg(color).bold())), area);
        hits.push((area, Hit::Button(button.signal)));
        x += width + 3;
    }
}

fn target_lines(targets: &[Entry]) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = targets
        .iter()
        .take(CONFIRM_LIST_MAX)
        .map(|entry| {
            Line::from(vec![
                Span::styled(format!("  {:<APP_WIDTH$.APP_WIDTH$}", entry.title), Style::new().bold()),
                Span::styled(format!("{:>3} proc  ", entry.pids.len()), Style::new().fg(MUTED)),
                Span::raw(human_kb(entry.total_kb())),
            ])
        })
        .collect();
    if targets.len() > CONFIRM_LIST_MAX {
        lines.push(Line::from(Span::styled(format!("  e mais {}", targets.len() - CONFIRM_LIST_MAX), Style::new().fg(MUTED))));
    }
    let pids: usize = targets.iter().map(|entry| entry.pids.len()).sum();
    let total: u64 = targets.iter().map(Entry::total_kb).sum();
    lines.push(Line::from(Span::styled(format!("  {pids} processo(s), {} no total", human_kb(total)), Style::new().fg(ACCENT))));
    lines
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(area.x + (area.width - width) / 2, area.y + (area.height - height) / 2, width, height)
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    use super::*;
    use crate::procs::{Process, Snapshot};

    fn screen(app: &mut App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(140, 40)).expect("terminal de teste");
        terminal.draw(|frame| draw(frame, app)).expect("desenho");
        terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect()
    }

    fn app() -> App {
        let scope = "/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-app.zen_browser.zen-1.scope";
        let process = |pid, name: &str, rss_kb| Process { pid, ppid: 1, name: name.into(), cgroup: scope.into(), rss_kb, ..Process::default() };
        App::with_snapshot(Snapshot::with_processes(vec![process(10, "zen", 2_000_000), process(11, "Isolated Web Co", 500_000)]), SortBy::Total)
    }

    #[test]
    fn draws_grouped_list_and_details() {
        let mut app = app();
        let text = screen(&mut app);
        assert!(text.contains("aplicações (1)"));
        assert!(text.contains("processos de zen"));
        assert!(text.contains("Isolated Web Co"));
    }

    #[test]
    fn confirms_before_killing_marked_items() {
        let mut app = app();
        app.on_key(KeyEvent::from(KeyCode::Char(' ')));
        app.on_key(KeyEvent::from(KeyCode::Enter));
        let text = screen(&mut app);
        assert!(text.contains("encerrar?"));
        assert!(text.contains("2 processo(s)"));
        assert!(text.contains("[f] forçar (SIGKILL)"));
        app.on_key(KeyEvent::from(KeyCode::Char('n')));
        assert!(app.modal.is_none());
        assert!(app.killing.is_none());
    }

    #[test]
    fn kills_only_the_selected_process_from_details() {
        let mut app = app();
        app.on_key(KeyEvent::from(KeyCode::Tab));
        app.on_key(KeyEvent::from(KeyCode::Down));
        app.on_key(KeyEvent::from(KeyCode::Enter));
        let text = screen(&mut app);
        assert!(text.contains("Isolated Web Co"));
        assert!(text.contains("1 processo(s)"));
        app.on_key(KeyEvent::from(KeyCode::Esc));
        assert!(app.modal.is_none());
    }
}
