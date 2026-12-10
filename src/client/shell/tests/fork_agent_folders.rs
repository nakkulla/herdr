use super::*;

const FOLDER: &str = r#"
[[ui.agent_folders]]
label = "worker"
tokens = ["worker", "other_worker"]
exclude_tokens = ["relay"]
"#;

const SECOND_FOLDER: &str = r#"
[[ui.agent_folders]]
label = "second"
tokens = ["relay"]
"#;

fn config(folders: &str, toggle_rows: u64) -> Config {
    let mut config: Config = toml::from_str(folders).unwrap();
    config.ui.sidebar_toggle_rows = toggle_rows;
    config.ui.status_indicators = crate::config::StatusIndicatorStyle::Symbols;
    config
}

fn state(config: &Config, count: u64) -> ClientShellState {
    let mut projection = snapshot();
    projection.agents = (1..=count)
        .map(|index| ClientShellAgent {
            pane_id: format!("pane_{index}"),
            workspace_id: "ws_1".into(),
            tab_id: "tab_1".into(),
            name: Some(format!("agent {index}")),
            display_agent: None,
            agent: Some("codex".into()),
            title: None,
            terminal_title: None,
            terminal_title_stripped: None,
            agent_status: match index {
                1 => AgentStatus::Working,
                3 => AgentStatus::Blocked,
                _ => AgentStatus::Idle,
            },
            state_change_seq: index,
            state_labels: Vec::new(),
            tokens: match index {
                1 => vec![("worker".into(), "any-value".into())],
                2 => vec![("worker".into(), "".into()), ("relay".into(), "".into())],
                3 => vec![("other_worker".into(), "".into())],
                _ => Vec::new(),
            },
            focused: index == 1,
        })
        .collect();
    projection.panes = projection
        .agents
        .iter()
        .map(|agent| ClientShellPane {
            pane_id: agent.pane_id.clone(),
            focused: agent.focused,
            ..projection.panes[0].clone()
        })
        .collect();
    let mut state = ClientShellState::new(ClientShellConfig::from_config(config));
    state.sidebar_section_split = 0.5;
    state.set_snapshot(Box::new(projection));
    state.set_pane_surface(surface());
    state
}

fn draw(state: &mut ClientShellState, height: u16) -> Buffer {
    state
        .compose(100, height)
        .unwrap()
        .to_ratatui_buffer()
        .unwrap()
}

fn click(state: &mut ClientShellState, x: u16, y: u16) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    })])
}

fn row(buffer: &Buffer, y: u16, width: u16) -> String {
    (0..width).map(|x| buffer[(x, y)].symbol()).collect()
}

fn first_header(state: &ClientShellState) -> u16 {
    state.hits.agent_sort_toggle.y + 2
}

#[test]
fn no_matching_folder_preserves_original_screen_and_hits() {
    let mut original = state(&config("", 0), 4);
    let mut empty = state(&config("[ui]\nagent_folders = []", 0), 4);
    let mut unmatched = state(&config(&FOLDER.replace("worker\"", "missing\""), 0), 4);
    for collapsed in [false, true] {
        original.sidebar_collapsed = collapsed;
        let expected = draw(&mut original, 28);
        assert_eq!(original.hits.agents.len(), 4);
        for candidate in [&mut empty, &mut unmatched] {
            candidate.sidebar_collapsed = collapsed;
            assert_eq!(draw(candidate, 28), expected);
            assert_eq!(candidate.hits.agents, original.hits.agents);
            assert_eq!(candidate.hits.agent_body, original.hits.agent_body);
            assert_eq!(candidate.hits.sidebar_toggle, original.hits.sidebar_toggle);
        }
    }
}

#[test]
fn always_show_keeps_empty_folders_clickable_in_both_sidebar_modes() {
    let folders = config(
        r#"
[[ui.agent_folders]]
label = "optional"
tokens = ["optional"]

[[ui.agent_folders]]
label = "pinned"
tokens = ["pinned"]
always_show = true
"#,
        2,
    );
    for count in [0, 2] {
        for collapsed in [false, true] {
            let mut state = state(&folders, count);
            state.sidebar_collapsed = collapsed;
            let buffer = draw(&mut state, 28);
            let [(head, label)] = state.hits.agent_folders.as_slice() else {
                panic!("expected only the pinned folder");
            };
            assert_eq!(label, "pinned");
            assert!(state
                .hits
                .agents
                .iter()
                .all(|(rect, _)| rect.y >= head.bottom()));
            let (x, y) = (head.x + head.width / 2, head.y);
            if collapsed {
                assert_eq!(row(&buffer, y, head.width).trim(), "·");
                assert_eq!(buffer[(x, y)].fg, state.config.palette.overlay0);
            } else {
                assert_eq!(row(&buffer, y, head.width).trim(), "▸ pinned");
            }
            assert!(click(&mut state, x, y).repaint);
            assert!(!state.sidebar_collapsed);
            state.set_pane_surface(surface());
            let opened = draw(&mut state, 28);
            let opened_head = state.hits.agent_folders[0].0;
            assert_eq!(
                row(&opened, opened_head.y, opened_head.width).trim(),
                "▾ pinned"
            );
        }
    }
}

#[test]
fn closed_header_uses_first_matching_valid_folder_and_highlights_focused_member() {
    let folders = format!(
        "[[ui.agent_folders]]\nlabel = \"\"\ntokens = [\"worker\"]\n\
         [[ui.agent_folders]]\nlabel = \"empty\"\ntokens = []\n{FOLDER}\n\
         [[ui.agent_folders]]\nlabel = \"later\"\ntokens = [\"other_worker\"]"
    );
    let mut state = state(&config(&folders, 0), 4);
    let buffer = draw(&mut state, 28);
    let y = first_header(&state);
    assert!(row(&buffer, y - 3, 8).starts_with("─"));
    assert_eq!(row(&buffer, y - 2, 7), " agents");
    assert_eq!(row(&buffer, y - 1, 25).trim(), "");
    assert_eq!(row(&buffer, y, 25).trim_end(), " ▸ worker");
    assert_eq!(row(&buffer, y + 1, 25).trim_end(), "  ×◐");
    assert_eq!(state.hits.agents[0].0.y, y + 2);
    assert_eq!(
        state
            .hits
            .agents
            .iter()
            .map(|(_, id)| id.as_str())
            .collect::<Vec<_>>(),
        ["pane_2", "pane_4"]
    );
    let palette = &state.config.palette;
    for (x, row) in [(1, y), (2, y + 1)] {
        assert_eq!(buffer[(x, row)].fg, palette.red);
        assert!(buffer[(x, row)].modifier.contains(Modifier::BOLD));
    }
    for row in y..y + 2 {
        assert!((0..25).all(|x| buffer[(x, row)].bg == palette.active_row_bg));
    }
}

#[test]
fn expanded_folders_show_members_below_their_header_with_the_folder_name() {
    let folders = format!("{FOLDER}{SECOND_FOLDER}");
    let mut state = state(&config(&folders, 2), 4);
    state
        .open_agent_folders
        .extend(["worker".into(), "second".into()]);
    let buffer = draw(&mut state, 36);
    let [(worker, _), (second, _)] = state.hits.agent_folders.as_slice() else {
        panic!("expected both folder headers");
    };
    let [(one, pane_one), (three, pane_three), (two, pane_two), (four, pane_four)] =
        state.hits.agents.as_slice()
    else {
        panic!("expected all four agents");
    };
    assert_eq!(
        [pane_one, pane_three, pane_two, pane_four],
        ["pane_1", "pane_3", "pane_2", "pane_4"]
    );
    assert!(worker.y < one.y && one.y < three.y && three.y < second.y);
    assert!(second.y < two.y && two.y < four.y);
    assert_eq!(row(&buffer, worker.y, worker.width).trim(), "▾ worker");
    assert_eq!(row(&buffer, second.y, second.width).trim(), "▾ second");
    for (rect, label) in [
        (one, "worker"),
        (three, "worker"),
        (two, "second"),
        (four, "client-shell"),
    ] {
        assert!(row(&buffer, rect.y, rect.width).contains(label));
    }
}

#[test]
fn scrolling_moves_headers_and_their_click_regions_with_the_list() {
    let folders = format!("{FOLDER}{SECOND_FOLDER}");
    let mut state = state(&config(&folders, 2), 30);
    let first = draw(&mut state, 28);
    let y = first_header(&state);
    let first_head = state.hits.agent_folders[0].0;
    let second_head = state.hits.agent_folders[1].0;
    assert_eq!(row(&first, y, first_head.width).trim(), "▸ worker");
    assert_eq!(
        row(&first, second_head.y, second_head.width).trim(),
        "▸ second"
    );
    state.agent_scroll = 1;
    let scrolled = draw(&mut state, 28);
    assert_eq!(
        state.hits.agent_folders,
        [(Rect::new(0, y, 24, 2), "second".into())]
    );
    assert_eq!(row(&scrolled, y, 24).trim(), "▸ second");
    assert_eq!(state.hits.agent_body.y, y);
    assert_eq!(state.hits.agent_scrollbar.y, y);
    assert_eq!(state.hits.agent_body.bottom(), state.hits.sidebar_toggle.y);
    assert!(click(&mut state, 4, y + 1).repaint);
    assert_eq!(row(&draw(&mut state, 28), y, 24).trim(), "▾ second");
    assert_eq!(state.agent_scroll, 1);
    assert!(click(&mut state, 4, y).repaint);
    assert_eq!(row(&draw(&mut state, 28), y, 24).trim(), "▸ second");
    assert_eq!(state.agent_scroll, 1);
}

#[test]
fn header_clips_to_one_line_when_the_list_is_short() {
    let mut state = state(&config(FOLDER, 2), 4);
    let short = (7..28)
        .find_map(|height| {
            let buffer = draw(&mut state, height);
            let y = first_header(&state);
            (state.hits.sidebar_toggle.y == y + 1).then_some((buffer, y))
        })
        .unwrap();
    let head = state.hits.agent_folders[0].0;
    assert_eq!(row(&short.0, short.1, head.width).trim(), "▸ worker");
    assert_eq!(state.hits.agent_body.height, 1);
    assert_eq!(head.height, 1);
    assert!(state.hits.agents.is_empty());
}

#[test]
fn expanded_status_overflow_leaves_room_for_plus() {
    let mut state = state(&config(FOLDER, 0), 28);
    let projection = state.snapshot.as_mut().unwrap();
    for agent in &mut projection.agents[3..] {
        agent.tokens.push(("worker".into(), "".into()));
    }
    let buffer = draw(&mut state, 28);
    assert_eq!(
        row(&buffer, first_header(&state) + 1, 25),
        format!("  ×◐{}+", "○".repeat(20))
    );
}

#[test]
fn either_header_row_opens_and_closes_and_member_click_focuses() {
    for offset in 0..2 {
        let mut state = state(&config(FOLDER, 0), 30);
        draw(&mut state, 28);
        let y = first_header(&state);
        assert!(click(&mut state, 4, y + offset).repaint);
        let buffer = draw(&mut state, 28);
        assert_eq!(
            row(&buffer, y, state.hits.agent_folders[0].0.width).trim_end(),
            " ▾ worker"
        );
        assert_eq!(state.hits.agents[1].1, "pane_3");
        assert_eq!(state.hits.agents[2].1, "pane_2");
        let (rect, pane) = &state.hits.agents[0];
        assert_eq!(pane, "pane_1");
        assert_eq!(rect.y, y + 2);
        assert_eq!(row(&buffer, rect.y, 4), "   ◐");
        let (x, member_y) = (rect.x, rect.y);
        let outcome = click(&mut state, x, member_y);
        assert!(outcome.actions.iter().any(|action| matches!(
            action,
            ClientShellAction::Endpoint { request, .. }
                if matches!(&request.method, crate::api::schema::Method::PaneFocus(target) if target.pane_id == "pane_1")
        )));
        assert!(click(&mut state, 4, y + offset).repaint);
        let buffer = draw(&mut state, 28);
        assert_eq!(
            row(&buffer, y, state.hits.agent_folders[0].0.width).trim_end(),
            " ▸ worker"
        );
    }
}

#[test]
fn expanded_toggle_takes_precedence_over_an_overlapping_folder_header() {
    let folders = config(&format!("{FOLDER}\nalways_show = true"), 0);
    for open in [false, true] {
        let mut state = state(&folders, 0);
        if open {
            state.open_agent_folders.insert("worker".into());
        }
        let buffer = draw(&mut state, 10);
        let toggle = state.hits.sidebar_toggle;
        let point = (toggle.x, toggle.y);
        assert_eq!(buffer[point].symbol(), "«");
        assert!(state
            .hits
            .agent_folders
            .iter()
            .any(|(rect, label)| label == "worker" && contains(*rect, point)));

        click(&mut state, point.0, point.1);

        assert!(state.sidebar_collapsed);
        assert_eq!(state.open_agent_folders.contains("worker"), open);
    }
}

#[test]
fn compact_block_wraps_preserves_agent_numbers_and_respects_toggle_rows() {
    for toggle_rows in [0, 2] {
        let mut state = state(&config(FOLDER, toggle_rows), 30);
        state.sidebar_collapsed = true;
        for agent in &mut state.snapshot.as_mut().unwrap().agents[3..8] {
            agent.tokens.push(("worker".into(), "".into()));
        }
        let buffer = draw(&mut state, 28);
        assert_eq!(row(&buffer, 14, 4), "───│");
        assert_eq!(row(&buffer, 15, 4), "×◐○│");
        assert_eq!(row(&buffer, 16, 4), "○○+│");
        assert_eq!(row(&buffer, 17, 4), "2 ○│");
        assert_eq!(row(&buffer, 18, 4), "9 ○│");
        assert_eq!(buffer[(2, 16)].bg, state.config.palette.active_row_bg);
        assert_eq!(buffer[(1, 27)].symbol(), "»");
        assert_eq!(
            state.hits.agents[0],
            (Rect::new(0, 17, 3, 1), "pane_2".into())
        );
        let last_agent = state.hits.agents.last().unwrap();
        assert_eq!(last_agent.0.bottom(), state.hits.sidebar_toggle.y);
        assert_ne!(last_agent.1, "pane_30");
    }
}

#[test]
fn clicking_either_compact_row_expands_and_reveals_the_selected_folder() {
    let folders = format!("{FOLDER}{SECOND_FOLDER}");
    for offset in 0..2 {
        let mut state = state(&config(&folders, 2), 30);
        state.open_agent_folders.insert("worker".into());
        for agent in &mut state.snapshot.as_mut().unwrap().agents[3..20] {
            agent.tokens.push(("worker".into(), "".into()));
        }
        state.sidebar_collapsed = true;
        state.agent_scroll = 6;
        draw(&mut state, 28);
        let (head, label) = &state.hits.agent_folders[1];
        assert_eq!(label, "second");
        let y = head.y + offset;
        let outcome = click(&mut state, 2, y);
        assert!(!state.sidebar_collapsed && state.sidebar_collapsed_manual);
        assert!(outcome.repaint && outcome.resize);
        state.set_pane_surface(surface());
        let buffer = draw(&mut state, 28);
        let (head, _) = state
            .hits
            .agent_folders
            .iter()
            .find(|(_, label)| label == "second")
            .unwrap();
        assert_eq!(row(&buffer, head.y, head.width).trim(), "▾ second");
        assert_eq!(state.hits.agents[0].1, "pane_2");
    }
}

#[test]
fn compact_block_clips_to_one_or_zero_lines() {
    let mut state = state(&config(FOLDER, 0), 4);
    state.sidebar_collapsed = true;
    let one = draw(&mut state, 7);
    assert_eq!(row(&one, 5, 4), "×◐ │");
    assert!(state.hits.agents.is_empty());
    let zero = draw(&mut state, 6);
    assert_eq!(row(&zero, 5, 4), " » │");
    assert!(state.hits.agents.is_empty());
}

#[test]
fn agent_view_and_multiple_endpoints_preserve_original_sidebar() {
    for collapsed in [false, true] {
        for multiple in [false, true] {
            let draw_case = |folders| {
                let mut state = state(&config(folders, 0), 4);
                if multiple {
                    let profile = SavedSshEndpoint {
                        id: crate::client::endpoint::ProfileId::parse(
                            "0123456789abcdef0123456789abcdef",
                        )
                        .unwrap(),
                        label: "Build".into(),
                        target: "dev@build.example".into(),
                        session: "agents".into(),
                        enabled: true,
                    };
                    state.set_endpoint_catalog(&[profile]);
                    assert_eq!(state.endpoints.len(), 2);
                } else {
                    let projection = state.snapshot.as_mut().unwrap();
                    projection.agent_view_label = Some("selected".into());
                    projection.agent_order = vec!["pane_3".into(), "pane_1".into()];
                }
                state.sidebar_collapsed = collapsed;
                let buffer = draw(&mut state, 28);
                (buffer, state.hits.agents, state.hits.endpoint_agents)
            };
            assert_eq!(draw_case(FOLDER), draw_case(""));
        }
    }
}

#[test]
fn waiting_with_local_snapshot_draws_open_folder_and_mouse_can_be_disabled() {
    let mut state = state(&config(FOLDER, 0), 4);
    state.pane_surface = None;
    let closed = draw(&mut state, 28);
    let y = first_header(&state);
    assert_eq!(row(&closed, y, 25).trim_end(), " ▸ worker");
    assert!(click(&mut state, 5, y).repaint);
    let opened = draw(&mut state, 28);
    assert_eq!(row(&opened, y, 25).trim_end(), " ▾ worker");
    assert_eq!(state.hits.agents[0].1, "pane_1");

    state.config.mouse_capture = false;
    draw(&mut state, 28);
    assert!(state.hits.agent_folders.is_empty());
    click(&mut state, 5, y);
    assert_eq!(row(&draw(&mut state, 28), y, 25).trim_end(), " ▾ worker");
    state.set_pane_surface(surface());
    draw(&mut state, 28);
    assert!(state.hits.agent_folders.is_empty());
    click(&mut state, 5, y);
    assert_eq!(row(&draw(&mut state, 28), y, 25).trim_end(), " ▾ worker");
}

#[test]
fn settings_reload_adds_retains_and_removes_folders() {
    let default = config("", 0);
    let enabled = config(FOLDER, 0);
    let mut state = state(&default, 4);
    let baseline = draw(&mut state, 28);
    for (config, invalid, header) in [
        (&enabled, &[][..], true),
        (&default, &["ui".into()][..], true),
        (&default, &[][..], false),
    ] {
        state.config.apply_live_config(config, &[], invalid);
        let buffer = draw(&mut state, 28);
        let y = first_header(&state);
        assert_eq!(row(&buffer, y, 25).trim_end() == " ▸ worker", header);
        if !header {
            assert_eq!(buffer, baseline);
        }
    }
}

#[test]
fn folder_clicks_restore_open_and_closed_state_from_preferences() {
    let folders = config(FOLDER, 2);
    let projection = state(&folders, 4).snapshot.unwrap();
    let directory = std::env::temp_dir().join(format!(
        "herdr-agent-folder-preferences-{}",
        std::process::id()
    ));
    std::fs::create_dir(&directory).unwrap();
    for collapsed in [false, true] {
        let path = directory.join(format!("{collapsed}.json"));
        let restart = || {
            let config =
                ClientShellConfig::from_config(&folders).with_preferences_path(path.clone());
            let mut state = ClientShellState::new(config);
            state.set_snapshot(projection.clone());
            state.set_pane_surface(surface());
            state
        };
        let mut state = restart();
        state.sidebar_collapsed = collapsed;
        draw(&mut state, 28);
        let head = state.hits.agent_folders[0].0;
        assert!(click(&mut state, head.x, head.y).repaint);

        let mut reopened = restart();
        let buffer = draw(&mut reopened, 28);
        let head = reopened.hits.agent_folders[0].0;
        assert_eq!(row(&buffer, head.y, head.width).trim(), "▾ worker");
        assert!(click(&mut reopened, head.x, head.y).repaint);

        let mut closed = restart();
        let buffer = draw(&mut closed, 28);
        let head = closed.hits.agent_folders[0].0;
        assert_eq!(row(&buffer, head.y, head.width).trim(), "▸ worker");
        std::fs::remove_file(path).unwrap();
    }
    std::fs::remove_dir(directory).unwrap();
}

#[test]
fn parses_defaults_and_token_conditions_and_rejects_invalid_type() {
    assert!(config("", 0).ui.agent_folders.is_empty());
    let enabled = config(FOLDER, 0);
    let [folder] = enabled.ui.agent_folders.as_slice() else {
        panic!("expected one folder");
    };
    assert_eq!(folder.label, "worker");
    assert_eq!(folder.tokens, ["worker", "other_worker"]);
    assert_eq!(folder.exclude_tokens, ["relay"]);
    assert!(toml::from_str::<Config>("[ui]\nagent_folders = 'worker'").is_err());
}
