//! [`FontReports`]: what has been told of fonts' outlines during one run of the content.

use std::cell::RefCell;
use std::rc::Rc;

/// What is told of a font's outlines.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum FontReport {
    Warning(String),
    Information(String),
}

impl FontReport {
    fn message(&self) -> &str {
        match self {
            Self::Warning(message) | Self::Information(message) => message,
        }
    }
}

/// What has been told of fonts during one run of the content, shared by every screen the
/// presentation makes: a screen made again makes its fonts again, and the same message each time
/// tells nothing new. A new run has a presentation of its own, so it tells of its fonts again,
/// even in the same process. Fonts are made as screens load, never while they run.
///
/// It holds one message for each font file the content names at most.
#[derive(Clone, Default, Debug)]
pub(crate) struct FontReports {
    told: Rc<RefCell<Vec<String>>>,
}

impl FontReports {
    /// Logs `report`, unless this run has told the same before.
    pub(crate) fn tell(&self, report: FontReport) {
        let mut told = self.told.borrow_mut();
        if told.iter().any(|message| message == report.message()) {
            return;
        }
        match &report {
            FontReport::Warning(message) => engine::log::warn!("{message}"),
            FontReport::Information(message) => engine::log::info!("{message}"),
        }
        told.push(report.message().to_string());
    }

    /// What has been told so far, in order.
    #[cfg(test)]
    pub(crate) fn told(&self) -> Vec<String> {
        self.told.borrow().clone()
    }
}
