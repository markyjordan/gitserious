use super::*;

#[test]
fn picker_navigation_wraps_selects_and_cancels() {
    let definitions = built_in_commit_types();
    let mut session = AuthoringSession::new(definitions, None);
    assert_eq!(session.stage, Stage::SelectType);

    press(&mut session, KeyCode::Up);
    assert_eq!(session.selected_type, definitions.len() - 1);
    press(&mut session, KeyCode::Down);
    assert_eq!(session.selected_type, 0);
    for unsupported in [KeyCode::Tab, KeyCode::Home, KeyCode::End, KeyCode::PageDown] {
        press(&mut session, unsupported);
        assert_eq!(session.selected_type, 0);
        assert_eq!(session.stage, Stage::SelectType);
    }
    press(&mut session, KeyCode::Enter);
    assert_eq!(session.stage, Stage::Compose);
    assert_eq!(session.composer.definition().id().as_str(), "feat");

    let mut cancelled = AuthoringSession::new(definitions, None);
    assert_eq!(
        cancelled.handle_event(key(KeyCode::Esc)),
        Some(AuthoringOutcome::Cancelled)
    );
}

#[test]
fn the_picker_ignores_text_until_enter_opens_the_subject() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::new(built_in_commit_types(), None);
    press(&mut session, KeyCode::Down);
    let picker = rendered_buffer(&mut session, 100, 30)?;
    typed(&mut session, "feat");
    paste(&mut session, "chore");
    press(&mut session, KeyCode::Backspace);
    assert_eq!(session.stage, Stage::SelectType);
    assert_eq!(rendered_buffer(&mut session, 100, 30)?, picker);

    press(&mut session, KeyCode::Enter);
    assert_eq!(session.stage, Stage::Compose);
    assert_eq!(session.composer.focus, MessageFieldId::Subject);
    assert!(rendered(&mut session, 100, 30)?.contains("fix(scope): description"));
    assert!(!session.composer.dirty());
    Ok(())
}

#[test]
fn left_and_right_switch_the_taxonomy_list() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::with_context(super::super::built_in_context()?);
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    let tabs = "  conventional  research  infra-ops";
    assert_eq!(row_text(&buffer, 100, 2).trim_end(), tabs);

    press(&mut session, KeyCode::Right);
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    assert_eq!(row_text(&buffer, 100, 2).trim_end(), tabs);
    assert!(picker_rows(&buffer, 100, 5..6)[0].starts_with("hypothesis "));
    assert_eq!(session.definition().id().as_str(), "hypothesis");

    press(&mut session, KeyCode::Right);
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    assert_eq!(row_text(&buffer, 100, 2).trim_end(), tabs);
    assert!(picker_rows(&buffer, 100, 5..6)[0].starts_with("provision "));
    assert_eq!(session.definition().id().as_str(), "provision");

    press(&mut session, KeyCode::Left);
    press(&mut session, KeyCode::Left);
    press(&mut session, KeyCode::Down);
    press(&mut session, KeyCode::Enter);
    assert_eq!(session.stage, Stage::Compose);
    assert_eq!(
        session.taxonomy().ok_or("missing taxonomy")?.id().as_str(),
        "conventional"
    );
    assert_eq!(session.composer.definition().id().as_str(), "fix");
    Ok(())
}

#[test]
fn the_picker_never_draws_the_typing_note_or_a_tab_hint() -> Result<(), Box<dyn Error>> {
    for (width, height) in [(80, 24), (100, 30), (60, 18)] {
        let mut session = AuthoringSession::with_context(super::super::built_in_context()?);
        let text = rendered(&mut session, width, height)?;
        for removed in ["Typing filters", "Changing the type later", "tab taxonomy"] {
            assert!(!text.contains(removed), "{removed} at {width}x{height}");
        }
        assert_eq!(
            hints(&session),
            [
                ("←/→", "taxonomy"),
                ("↑/↓", "move"),
                ("ctrl+g", "stage"),
                ("enter", "select"),
                ("esc", "back"),
            ]
        );
    }
    Ok(())
}

#[test]
fn the_selection_stays_visible_when_the_list_is_taller_than_the_panel() -> Result<(), Box<dyn Error>>
{
    let mut session = AuthoringSession::new(&more_types_than_the_smallest_picker_shows()?, None);
    let shown = |session: &mut AuthoringSession| -> Result<Vec<String>, Box<dyn Error>> {
        let buffer = rendered_buffer(session, 100, 18)?;
        let selected = session.definition().id().to_string();
        let rows = picker_rows(&buffer, 100, 5..13);
        let row = rows
            .iter()
            .position(|row| row.split_whitespace().next() == Some(selected.as_str()))
            .ok_or("the selection scrolled out of view")?;
        assert_eq!(
            buffer[(3, 5 + u16::try_from(row)?)].bg,
            theme().cursor,
            "{selected} is highlighted"
        );
        Ok(rows
            .iter()
            .map(|row| row.split_whitespace().next().unwrap_or("").to_owned())
            .collect())
    };
    let top = [
        "feat", "fix", "refactor", "perf", "test", "docs", "chore", "build",
    ];
    assert_eq!(shown(&mut session)?, top);
    press(&mut session, KeyCode::Up);
    assert_eq!(
        shown(&mut session)?,
        [
            "chore", "build", "ci", "style", "revert", "lint", "deps", "release"
        ]
    );
    press(&mut session, KeyCode::Down);
    assert_eq!(shown(&mut session)?, top);
    press(&mut session, KeyCode::Up);
    assert_eq!(shown(&mut session)?[0], "chore");
    press(&mut session, KeyCode::Up);
    assert_eq!(
        shown(&mut session)?[0],
        "chore",
        "moving up inside the view does not scroll"
    );
    Ok(())
}
#[test]
fn clicking_a_taxonomy_or_a_type_row_selects_it() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::with_context(super::super::built_in_context()?);
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    let conventional = find_ascii(&buffer, 100, 30, "conventional").ok_or("missing tab")?;
    let research = find_ascii(&buffer, 100, 30, "research").ok_or("missing tab")?;
    for x in conventional.0..(conventional.0 + 12) {
        let cell = &buffer[(x, conventional.1)];
        assert_eq!((cell.fg, cell.bg), (theme().text, theme().band));
        assert!(cell.modifier.contains(Modifier::BOLD));
        assert!(!cell.modifier.contains(Modifier::UNDERLINED));
    }
    assert_eq!(row_text(&buffer, 100, 3), "⎽".repeat(100));
    for x in 0..100 {
        let expected_fg = if (conventional.0..conventional.0 + 12).contains(&x) {
            theme().text
        } else {
            theme().rule
        };
        assert_eq!(
            (buffer[(x, 3)].fg, buffer[(x, 3)].bg),
            (expected_fg, theme().band),
            "rule cell at ({x}, 3)"
        );
    }
    assert_eq!(
        (buffer[research].fg, buffer[research].bg),
        (theme().dim, theme().band)
    );
    assert!(!buffer[research].modifier.contains(Modifier::UNDERLINED));

    assert!(
        session
            .handle_event(left_click(research.0 + 7, research.1))
            .is_none()
    );
    assert_eq!(
        session.taxonomy().ok_or("missing taxonomy")?.id().as_str(),
        "research"
    );
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    for x in research.0..(research.0 + 8) {
        let cell = &buffer[(x, research.1)];
        assert_eq!((cell.fg, cell.bg), (theme().text, theme().band));
        assert!(cell.modifier.contains(Modifier::BOLD));
        assert!(!cell.modifier.contains(Modifier::UNDERLINED));
    }
    assert_eq!(row_text(&buffer, 100, 3), "⎽".repeat(100));
    for x in 0..100 {
        let expected_fg = if (research.0..research.0 + 8).contains(&x) {
            theme().text
        } else {
            theme().rule
        };
        assert_eq!(
            (buffer[(x, 3)].fg, buffer[(x, 3)].bg),
            (expected_fg, theme().band),
            "rule cell at ({x}, 3)"
        );
    }
    assert_eq!(
        (buffer[conventional].fg, buffer[conventional].bg),
        (theme().dim, theme().band)
    );
    let eval = find_ascii(&buffer, 100, 30, "eval ").ok_or("missing eval row")?;
    assert!(session.handle_event(left_click(98, eval.1)).is_none());
    assert_eq!(session.stage, Stage::SelectType);
    assert_eq!(session.definition().id().as_str(), "eval");
    press(&mut session, KeyCode::Enter);
    assert_eq!(session.composer.definition().id().as_str(), "eval");
    assert_eq!(session.stage, Stage::Compose);
    Ok(())
}

#[test]
fn type_rows_show_descriptions_and_highlight_the_selection() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::new(built_in_commit_types(), None);
    press(&mut session, KeyCode::Down);
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    assert!(reversed_positions(&buffer, 100, 30).is_empty());
    assert_eq!(row_text(&buffer, 100, 1).trim_end(), "");

    let panel_rows = (0..30)
        .filter(|y| [theme().band, theme().cursor].contains(&buffer[(0, *y)].bg))
        .collect::<Vec<_>>();
    assert_eq!(panel_rows, (1..29).collect::<Vec<_>>(), "full body panel");
    for (x, y) in [(0, 1), (99, 1), (0, 28), (99, 28)] {
        assert_eq!(buffer[(x, y)].bg, theme().band, "panel at ({x}, {y})");
    }

    assert_eq!(find_ascii(&buffer, 100, 30, "feat"), Some((2, 5)));
    assert_eq!(
        find_ascii(&buffer, 100, 30, "An addition or expansion of capability."),
        Some((12, 5))
    );
    assert_eq!(
        (buffer[(2, 5)].fg, buffer[(2, 5)].bg),
        (theme().text, theme().band)
    );
    assert_eq!(
        (buffer[(12, 5)].fg, buffer[(12, 5)].bg),
        (theme().dim, theme().band)
    );

    assert_eq!(
        row_text(&buffer, 100, 6).trim_end(),
        "  fix       A causal correction of an observed failure or incorrect behavior."
    );
    for column in 0..100 {
        let cell = &buffer[(column, 6)];
        assert_eq!((cell.fg, cell.bg), (theme().ground, theme().cursor));
        assert!(cell.modifier.contains(Modifier::BOLD), "bold at {column}");
    }
    Ok(())
}

#[test]
fn every_shipped_description_shows_in_full_at_100_columns() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::with_context(super::super::built_in_context()?);
    for taxonomy in built_in_taxonomies() {
        assert_eq!(
            session.taxonomy().ok_or("missing taxonomy")?.id(),
            taxonomy.id()
        );
        let buffer = rendered_buffer(&mut session, 100, 30)?;
        let rows = picker_rows(&buffer, 100, 5..28);
        for (row, definition) in rows.iter().zip(taxonomy.commit_types()) {
            let (key, description) = row.split_once(' ').ok_or("missing description")?;
            assert_eq!(key, definition.id().as_str());
            assert_eq!(description.trim_start(), definition.description());
        }
        assert_eq!(rows[taxonomy.commit_types().len()], "");
        press(&mut session, KeyCode::Right);
    }
    Ok(())
}

#[test]
fn a_description_longer_than_its_room_ends_in_an_ellipsis() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::with_context(super::super::built_in_context()?);
    press(&mut session, KeyCode::Right);
    press(&mut session, KeyCode::Down);
    let buffer = rendered_buffer(&mut session, 80, 30)?;
    let description = session.definition().description();
    assert_eq!(session.definition().id().as_str(), "data");
    assert_eq!(description.chars().count(), 75);
    assert_eq!(
        row_text(&buffer, 80, 6),
        format!("  data        {}…  ", &description[..63]),
        "64 columns of room after the 12-column key"
    );
    for column in 0..80 {
        assert_eq!(
            buffer[(column, 6)].bg,
            theme().cursor,
            "selected at {column}"
        );
    }
    Ok(())
}

#[test]
fn the_cut_is_measured_in_display_width() -> Result<(), Box<dyn Error>> {
    let wide = CommitTypeDefinition::new(
        Some(SchemaVersion::V1),
        CommitTypeId::new("wide")?,
        "幅".repeat(50),
        vec![property("reason", PropertyRequirement::Required)?],
    )?;
    let mut session = AuthoringSession::new(&[wide], None);
    let buffer = rendered_buffer(&mut session, 100, 30)?;
    assert_eq!(find_ascii(&buffer, 100, 30, "幅"), Some((8, 5)));
    assert_eq!(find_ascii(&buffer, 100, 30, "…"), Some((96, 5)));
    assert_eq!(
        row_text(&buffer, 100, 5).trim_end().chars().last(),
        Some('…')
    );
    Ok(())
}
#[test]
fn the_panel_spans_the_width_with_a_rule_under_the_tabs() -> Result<(), Box<dyn Error>> {
    for width in [66, 100] {
        let mut session = AuthoringSession::with_context(super::super::built_in_context()?);
        let buffer = rendered_buffer(&mut session, width, 30)?;
        for y in 1..=5 {
            for x in [0, width - 1] {
                let bg = buffer[(x, y)].bg;
                assert!(
                    bg == theme().band || bg == theme().cursor,
                    "panel at ({x}, {y})"
                );
            }
        }
        assert_eq!(
            row_text(&buffer, width, 2).trim_end(),
            "  conventional  research  infra-ops",
            "only the tabs at {width} columns"
        );
        assert_eq!(
            row_text(&buffer, width, 3),
            "⎽".repeat(usize::from(width)),
            "the U+23BD rule with integrated active bar at {width} columns"
        );
        for x in 0..width {
            let expected_fg = if (2..14).contains(&x) {
                theme().text
            } else {
                theme().rule
            };
            assert_eq!(
                (buffer[(x, 3)].fg, buffer[(x, 3)].bg),
                (expected_fg, theme().band),
                "the rule at ({x}, 3)"
            );
        }
        assert_eq!(
            row_text(&buffer, width, 4).trim_end(),
            "",
            "blank row between the rule and the type list at {width} columns"
        );
        assert!(picker_rows(&buffer, width, 5..6)[0].starts_with("feat "));
    }
    Ok(())
}

#[test]
fn type_picker_renders_the_complete_effective_conventional_catalog() -> Result<(), Box<dyn Error>> {
    let definitions = built_in_commit_types();
    assert_eq!(
        definitions
            .iter()
            .map(|definition| definition.id().as_str())
            .collect::<Vec<_>>(),
        [
            "feat", "fix", "refactor", "perf", "test", "docs", "chore", "build", "ci", "style",
            "revert",
        ]
    );

    let mut session = AuthoringSession::new(definitions, None);
    let buffer = rendered_buffer(&mut session, 120, 30)?;
    for (index, definition) in definitions.iter().enumerate() {
        assert_eq!(
            row_text(&buffer, 120, 5 + u16::try_from(index)?).trim_end(),
            format!(
                "  {:<10}{}",
                definition.id().as_str(),
                definition.description()
            )
        );
    }
    Ok(())
}
#[test]
fn a_taller_terminal_scrolls_the_type_list_back_to_fill_it() -> Result<(), Box<dyn Error>> {
    let mut session = AuthoringSession::new(&more_types_than_the_smallest_picker_shows()?, None);
    press(&mut session, KeyCode::Up);
    let short = rendered_buffer(&mut session, 100, 18)?;
    assert_eq!(
        picker_rows(&short, 100, 5..6)[0].split_whitespace().next(),
        Some("chore")
    );
    let tall = rendered_buffer(&mut session, 100, 30)?;
    let rows = picker_rows(&tall, 100, 5..19);
    assert_eq!(rows[0].split_whitespace().next(), Some("feat"));
    assert_eq!(rows[13].split_whitespace().next(), Some("release"));
    assert_eq!(session.type_offset, 0);
    Ok(())
}

fn more_types_than_the_smallest_picker_shows() -> Result<Vec<CommitTypeDefinition>, Box<dyn Error>>
{
    let mut definitions = built_in_commit_types().to_vec();
    for id in ["lint", "deps", "release"] {
        definitions.push(CommitTypeDefinition::new(
            Some(SchemaVersion::V1),
            CommitTypeId::new(id)?,
            format!("A {id} change."),
            vec![property("reason", PropertyRequirement::Required)?],
        )?);
    }
    Ok(definitions)
}
