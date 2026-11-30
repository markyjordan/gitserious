use gitserious_cli::{help_topics, styled_help};
use gitserious_tui::HelpPage;

/// The CLI's Help topics as TUI pages.
pub fn help_pages() -> Vec<HelpPage> {
    help_topics()
        .into_iter()
        .map(|topic| {
            let command = topic.command.clone();
            HelpPage::styled(topic.title, topic.command.as_deref(), move |width| {
                styled_help(command.as_deref(), width)
            })
        })
        .collect()
}
