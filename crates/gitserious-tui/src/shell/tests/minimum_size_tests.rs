use super::*;

/// Draws `root` at exactly the minimum size and checks that nothing says the terminal is too
/// small and that each of `shows` appears whole on screen.
fn fits(name: &str, root: &mut Root, shows: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;
    let text = rendered(&terminal);
    assert!(!text.contains("too small"), "{name}\n{text}");
    for needle in shows {
        assert!(text.contains(needle), "{name} cuts {needle:?}\n{text}");
    }
    Ok(())
}

fn pressed(mut root: Root, capabilities: Capabilities<'_>, events: Vec<Event>) -> Root {
    for event in events {
        root.handle_event(event, capabilities);
    }
    root
}

fn typed(text: &str) -> Vec<Event> {
    text.chars().map(|c| key(KeyCode::Char(c))).collect()
}

#[test]
fn every_page_and_its_editors_and_modals_fit_the_minimum_terminal()
-> Result<(), Box<dyn std::error::Error>> {
    let fresh = of(&Services);
    let home = || new_root(InitialPage::Home, fresh, pages(40));
    fits(
        "Home",
        &mut home(),
        &["▀███▀", home::TAGLINE, "initialize gitserious", "q quit"],
    )?;
    fits(
        "Home's palette",
        &mut pressed(home(), fresh, typed("/")),
        &["Open Home", "Quit", "[esc] close"],
    )?;
    fits(
        "Home's init editor",
        &mut pressed(home(), fresh, vec![key(KeyCode::Enter)]),
        &[
            "commit message taxonomies",
            "initialize gitserious",
            ".gitserious/     local state Git ignores",
            "gitserious.toml  the project's taxonomies",
            "esc back",
        ],
    )?;

    let help = || new_root(InitialPage::Help { command: None }, fresh, pages(40));
    fits(
        "Help",
        &mut help(),
        &["1 Overview", "GITSERIOUS(1)", "1-4 jump"],
    )?;
    let mut searching = pressed(help(), fresh, vec![key(KeyCode::Right)]);
    search(&mut searching, "line 2");
    fits(
        "Help's search",
        &mut searching,
        &["/line 2", "← pages  ↑↓/jk scroll  n/N match  esc close"],
    )?;
    fits(
        "Help's palette",
        &mut pressed(help(), fresh, typed("/")),
        &["Open Help", "[esc] close"],
    )?;

    let ready = of(&Ready);
    fits(
        "Commit",
        &mut on_commit_page(&Ready),
        &["Staged  2", "enter start commit", "q quit"],
    )?;
    fits(
        "Commit's palette",
        &mut pressed(on_commit_page(&Ready), ready, typed("/")),
        &["Refresh repository", "[esc] close"],
    )?;
    let picking = || pressed(on_commit_page(&Ready), ready, vec![key(KeyCode::Enter)]);
    fits(
        "Commit's type picker",
        &mut picking(),
        &["conventional", "feat", "fix", "SELECT"],
    )?;
    let composing = || {
        pressed(
            picking(),
            ready,
            vec![key(KeyCode::Enter), Event::Paste(": open the page".into())],
        )
    };
    fits(
        "Commit's composer",
        &mut composing(),
        &["feat: open the page", "intent:", "to go", "EDIT"],
    )?;
    fits(
        "Commit's staging view",
        &mut pressed(composing(), ready, vec![control_g()]),
        &["Staged  2", "STAGE", "ctrl+g back"],
    )?;
    let mut quitting = rejected_review_with(&Services);
    quitting.handle_event(key(KeyCode::Char('q')), of(&Services));
    fits(
        "the quit prompt",
        &mut quitting,
        &["Discard unapplied changes and quit?", "y discard and quit"],
    )?;

    let config = || new_root(InitialPage::Config, fresh, Vec::new());
    fits(
        "Config's project",
        &mut config(),
        &[
            "1 Project",
            "No gitserious configuration found in this project.",
            "initialize gitserious",
        ],
    )?;
    fits(
        "Config's palette",
        &mut pressed(config(), fresh, typed("/")),
        &[
            "Initialize project",
            "enter",
            "Switch to Library",
            "Quit",
            "[esc] close",
        ],
    )?;
    let library = || {
        pressed(
            config(),
            fresh,
            vec![key(KeyCode::Char('2')), key(KeyCode::Down)],
        )
    };
    fits(
        "Config's Library",
        &mut library(),
        &[
            "Commit message taxonomy library",
            "built-in  10 types  v1",
            "Taxonomy research",
            "f fork",
        ],
    )?;
    fits(
        "Config's edit form",
        &mut pressed(library(), fresh, typed("f")),
        &["research-fork", "Name", "EDIT", "esc cancel", "13/80"],
    )?;
    Ok(())
}
