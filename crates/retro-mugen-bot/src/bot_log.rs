//! [`BotLog`]: what the bot prints of what happens, one plain line each, after the seconds since it
//! started. The transport's own connection log (`netplay-transport`, through `log`) is printed
//! among them, its warnings marked.

use std::fmt::Display;
use std::io::Write;
use std::time::Instant;

/// The `log` targets of the transport's records: its crate's name, and the link's. Other crates'
/// records, WebRTC's among them, stay out of the bot's lines: those name addresses.
const TRANSPORT_LOG_TARGETS: [&str; 2] = ["netplay_transport", "engine_net"];

/// Where the bot's lines go: the standard output, flushed at each line so that whoever reads it
/// from a pipe sees each line as it happens.
#[derive(Clone, Copy)]
pub struct BotLog {
    started: Instant,
}

impl BotLog {
    pub fn new(started: Instant) -> Self {
        Self { started }
    }

    /// Prints `text` as a line.
    pub fn line(&self, text: impl Display) {
        let seconds = self.started.elapsed().as_secs_f64();
        let mut output = std::io::stdout().lock();
        let _ = writeln!(output, "[{seconds:9.3}] {text}");
        let _ = output.flush();
    }

    /// Prints the transport's connection log among the bot's lines, from now on. Only once a run.
    pub fn print_transport_log(&self) {
        let logger: &'static TransportLogger = Box::leak(Box::new(TransportLogger { log: *self }));
        if log::set_logger(logger).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
    }

    /// Prints each of `lines`.
    pub fn lines<T: Display>(&self, lines: impl IntoIterator<Item = T>) {
        for text in lines {
            self.line(text);
        }
    }
}

/// The transport's `log` records, as the bot's lines.
struct TransportLogger {
    log: BotLog,
}

impl log::Log for TransportLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        let target = metadata.target();
        metadata.level() <= log::Level::Info && TRANSPORT_LOG_TARGETS.iter().any(|ours| target.starts_with(ours))
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        match record.level() {
            log::Level::Error | log::Level::Warn => self.log.line(format_args!("warning: {}", record.args())),
            log::Level::Info | log::Level::Debug | log::Level::Trace => self.log.line(record.args()),
        }
    }

    fn flush(&self) {}
}
