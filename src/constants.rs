use std::time::Duration;

use ratatui::style::Color;

/// Nome do programa, usado nos caminhos e no título.
pub const APP_NAME: &str = "pmkill";
/// Arquivo de log dentro do diretório de estado.
pub const LOG_FILE: &str = "pmkill.log";

/// Intervalo entre leituras automáticas do /proc.
pub const REFRESH_EVERY: Duration = Duration::from_secs(2);
/// Intervalo entre quadros enquanto algo anima.
pub const FRAME: Duration = Duration::from_millis(33);
/// Intervalo entre quadros com a tela parada.
pub const IDLE_FRAME: Duration = Duration::from_millis(250);
/// Tempo que a mensagem fica na barra de status.
pub const STATUS_FOR: Duration = Duration::from_secs(6);

/// Tempo que um processo tem para sair depois do SIGTERM.
pub const TERM_GRACE: Duration = Duration::from_secs(5);
/// Tempo esperando o kernel recolher o processo depois do SIGKILL.
pub const KILL_GRACE: Duration = Duration::from_secs(1);
/// Intervalo entre as checagens de quem ainda está vivo.
pub const ALIVE_POLL: Duration = Duration::from_millis(100);
/// Segundos máximos esperando o `docker ps` responder.
pub const DOCKER_LIST_TIMEOUT: &str = "2";

/// Quilobytes em um megabyte.
pub const KB_PER_MB: u64 = 1024;
/// Quilobytes em um gigabyte.
pub const KB_PER_GB: u64 = 1024 * 1024;
/// A partir daqui o consumo aparece em amarelo.
pub const HEAVY_KB: u64 = 300 * KB_PER_MB;
/// A partir daqui o consumo aparece em vermelho.
pub const HUGE_KB: u64 = KB_PER_GB;
/// Fração de uso em que a barra de memória fica amarela.
pub const GAUGE_WARN: f64 = 0.6;
/// Fração de uso em que a barra de memória fica vermelha.
pub const GAUGE_BAD: f64 = 0.85;

/// Quantos nomes de processo entram no resumo de um app.
pub const SUMMARY_NAMES: usize = 4;
/// Sufixos de id de flatpak genéricos demais para servir de nome.
pub const GENERIC_FLATPAK_SUFFIXES: &[&str] = &["client", "app", "desktop"];
/// Quantos alvos o modal de confirmação lista antes de resumir.
pub const CONFIRM_LIST_MAX: usize = 8;

/// Linhas do cabeçalho com o uso de memória.
pub const HEADER_HEIGHT: u16 = 4;
/// Porcentagem da altura usada pela lista.
pub const LIST_PERCENT: u16 = 62;
/// Largura da coluna de marcação.
pub const MARK_WIDTH: u16 = 3;
/// Largura da coluna com o nome da aplicação na visão de aplicações.
pub const APP_WIDTH: usize = 28;
/// Largura da coluna de aplicação na visão de processos.
pub const OWNER_WIDTH: u16 = 22;
/// Largura da coluna com a contagem de processos.
pub const COUNT_WIDTH: u16 = 5;
/// Largura das colunas de memória.
pub const SIZE_WIDTH: u16 = 9;
/// Largura da coluna de pid.
pub const PID_WIDTH: u16 = 8;
/// Largura da coluna de usuário.
pub const USER_WIDTH: u16 = 10;
/// Largura da coluna com o nome do processo.
pub const NAME_WIDTH: u16 = 16;
/// Largura mínima da última coluna.
pub const DETAIL_MIN_WIDTH: u16 = 10;
/// Linhas puladas por PageUp e PageDown.
pub const PAGE: usize = 10;

/// Cor de destaque.
pub const ACCENT: Color = Color::Cyan;
/// Cor de texto secundário.
pub const MUTED: Color = Color::DarkGray;
/// Cor de sucesso.
pub const OK: Color = Color::Green;
/// Cor de erro.
pub const BAD: Color = Color::Red;
/// Cor de aviso.
pub const WARN: Color = Color::Yellow;
/// Fundo da linha selecionada.
pub const SELECTED_BG: Color = Color::Rgb(40, 46, 60);

/// Quadros do indicador de atividade.
pub const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// Duração de cada quadro do indicador de atividade.
pub const SPINNER_STEP: Duration = Duration::from_millis(80);

/// Texto da ajuda.
pub const HELP: &[&str] = &[
    "Navegação",
    "  j/k ou setas      move a seleção · PgUp/PgDn pula · Home/End vai às pontas",
    "  Tab ou ←/→        troca entre a lista e os processos do item",
    "  clique            seleciona · clique na coluna da marca marca/desmarca",
    "",
    "Seleção",
    "  espaço            marca/desmarca e desce · a marca/desmarca todos",
    "  Esc               limpa as marcas e o filtro",
    "",
    "Encerrar",
    "  Enter, d ou x     encerra os marcados (ou o selecionado) depois de confirmar",
    "                    no painel de processos, encerra só o processo selecionado",
    "  no modal          s = SIGTERM · f = SIGKILL · n = cancelar",
    "",
    "Visão",
    "  g                 alterna entre aplicações e processos",
    "  o                 troca a ordem: total, RAM, swap",
    "  /                 filtra por nome, aplicação ou comando",
    "  r                 recarrega agora",
    "",
    "  q sai · ? fecha esta ajuda",
];
