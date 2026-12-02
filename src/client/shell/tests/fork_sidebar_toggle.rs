use super::*;

fn state(rows: u64, multiple: bool) -> ClientShellState {
    let mut config = Config::default();
    config.ui.sidebar_toggle_rows = rows;
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    state.sidebar_section_split = 0.5;

    let mut projection = snapshot();
    projection.update_available = Some("0.99.0".into());
    projection.agents = (1..=30)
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
            agent_status: AgentStatus::Idle,
            state_change_seq: index,
            state_labels: Vec::new(),
            tokens: Vec::new(),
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
    if multiple {
        let profile = SavedSshEndpoint {
            id: crate::client::endpoint::ProfileId::parse("0123456789abcdef0123456789abcdef")
                .unwrap(),
            label: "Build".into(),
            target: "dev@build.example".into(),
            session: "agents".into(),
            enabled: true,
        };
        let remote = ClientEndpointId::Ssh(profile.id.clone());
        state.set_endpoint_catalog(&[profile]);
        state.set_endpoint_status(&remote, ClientEndpointStatus::Online);
        state.set_endpoint_snapshot(&remote, Box::new(snapshot()));
    }
    state.set_snapshot(Box::new(projection));
    state.set_pane_surface(surface());
    state
}

fn render(state: &mut ClientShellState, height: u16) -> Buffer {
    state
        .compose(100, height)
        .unwrap()
        .to_ratatui_buffer()
        .unwrap()
}

fn click(state: &mut ClientShellState, column: u16, row: u16) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })])
}

fn assert_agent_areas_above_button(hits: &ShellHitMap) {
    let y = hits.sidebar_toggle.y;
    for area in [hits.agent_body, hits.agent_scrollbar]
        .into_iter()
        .chain(hits.agents.iter().map(|(area, _)| *area))
        .chain(hits.endpoint_agents.iter().map(|(area, _, _)| *area))
    {
        assert!(area.is_empty() || area.bottom() <= y, "{area:?}");
    }
}

#[test]
fn default_toggle_is_the_original_single_cell() {
    for multiple in [false, true] {
        let mut state = state(0, multiple);
        let buffer = render(&mut state, 28);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(24, 27, 1, 1));
        assert_eq!(buffer[(24, 27)].symbol(), "«");
        state.sidebar_collapsed = true;
        let buffer = render(&mut state, 28);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 27, 1, 1));
        assert_eq!(buffer[(1, 27)].symbol(), "»");
    }
}

#[test]
fn expanded_corners_toggle_and_the_divider_starts_a_width_drag() {
    for multiple in [false, true] {
        for (x, y) in [(0, 26), (24, 26), (0, 27), (24, 27)] {
            let mut state = state(2, multiple);
            render(&mut state, 28);
            assert_eq!(state.hits.sidebar_toggle, Rect::new(0, 26, 25, 2));
            assert_eq!(state.hits.agent_body.bottom(), 26);
            assert!(!state.hits.agent_scrollbar.is_empty());
            assert_agent_areas_above_button(&state.hits);
            let outcome = click(&mut state, x, y);
            assert!(state.sidebar_collapsed && state.sidebar_collapsed_manual);
            assert!(outcome.repaint && outcome.resize);
        }
        let mut state = state(2, multiple);
        render(&mut state, 28);
        click(&mut state, 25, 27);
        assert!(!state.sidebar_collapsed);
        assert!(matches!(
            state.chrome_drag,
            Some(ClientChromeDrag::SidebarWidth)
        ));
    }
}

#[test]
fn compact_cells_toggle_with_the_divider_and_attention_style_preserved() {
    for multiple in [false, true] {
        for y in 26..28 {
            for x in 0..4 {
                let mut state = state(2, multiple);
                state.sidebar_collapsed = true;
                let buffer = render(&mut state, 28);
                assert_eq!(state.hits.sidebar_toggle, Rect::new(0, 26, 4, 2));
                assert_agent_areas_above_button(&state.hits);
                if !multiple {
                    assert_eq!(state.hits.agents.len(), 11);
                    assert_eq!(state.hits.agents.last().unwrap().0.bottom(), 26);
                }
                let palette = &state.config.palette;
                assert_eq!(buffer[(1, y)].symbol(), "»");
                assert_eq!(
                    buffer[(1, y)].fg,
                    if multiple {
                        palette.overlay0
                    } else {
                        palette.accent
                    }
                );
                assert_eq!(buffer[(1, y)].modifier.contains(Modifier::BOLD), !multiple);
                assert_eq!(
                    buffer[(x, y)].bg,
                    if x == 3 {
                        palette.sidebar_bg
                    } else {
                        palette.surface0
                    }
                );
                assert_eq!(buffer[(3, y)].symbol(), "│");
                let outcome = click(&mut state, x, y);
                assert!(!state.sidebar_collapsed && state.sidebar_collapsed_manual);
                assert!(outcome.repaint && outcome.resize);
            }
        }
    }
}

fn row_text(buffer: &Buffer, y: u16, width: u16) -> String {
    (0..width).map(|x| buffer[(x, y)].symbol()).collect()
}

#[test]
fn expanded_labels_fit_and_use_the_first_binding() {
    let mut state = state(2, false);
    state.config.mouse_capture = false;
    let buffer = render(&mut state, 28);
    assert_eq!(
        row_text(&buffer, 26, 25),
        format!(" « hide{:>18}", "prefix+b")
    );
    assert_eq!(row_text(&buffer, 27, 25).trim(), "«");
    assert_eq!(buffer[(24, 27)].bg, state.config.palette.surface0);

    let bindings = &mut state.config.keybinds.keybinds.toggle_sidebar.bindings;
    bindings.push(
        crate::config::ActionKeybinds::prefix("s")
            .bindings
            .remove(0),
    );
    assert_eq!(
        row_text(&render(&mut state, 28), 26, 25),
        format!(" « hide{:>18}", "prefix+b")
    );

    state.config.keybinds.keybinds.toggle_sidebar.bindings[0].label =
        "a label too long for the sidebar".into();
    assert_eq!(
        row_text(&render(&mut state, 28), 26, 25).trim_end(),
        " « hide"
    );
    state
        .config
        .keybinds
        .keybinds
        .toggle_sidebar
        .bindings
        .clear();
    assert_eq!(
        row_text(&render(&mut state, 28), 26, 25).trim_end(),
        " « hide"
    );

    state.config.sidebar_min_width = 2;
    for width in [2, 6] {
        state.sidebar_width = width;
        assert_eq!(row_text(&render(&mut state, 28), 26, width - 1).trim(), "«");
    }
}

#[test]
fn connection_waiting_screen_reserves_and_routes_the_same_button() {
    for multiple in [false, true] {
        let mut state = state(2, multiple);
        state.pane_surface = None;
        let buffer = render(&mut state, 28);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(0, 26, 25, 2));
        assert_eq!(row_text(&buffer, 26, 7), " « hide");
        assert_eq!(state.hits.agent_body.bottom(), 26);
        assert_agent_areas_above_button(&state.hits);
        click(&mut state, 0, 26);
        assert!(state.sidebar_collapsed);
    }
}

#[test]
fn toggle_clamps_to_available_rows_and_falls_back_when_none_are_available() {
    for multiple in [false, true] {
        let mut state = state(u64::MAX, multiple);
        render(&mut state, 8);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(0, 7, 25, 1));
        let buffer = render(&mut state, 6);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(24, 5, 1, 1));
        assert_eq!(buffer[(24, 5)].symbol(), "«");

        state.sidebar_collapsed = true;
        render(&mut state, 7);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(0, 5, 4, 2));
        assert_agent_areas_above_button(&state.hits);
        let buffer = render(&mut state, 6);
        assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 5, 1, 1));
        assert_eq!(buffer[(1, 5)].symbol(), "»");
    }
}

#[test]
fn parsed_toggle_size_updates_on_live_config_application() {
    let default: Config = toml::from_str("[ui]").unwrap();
    let enabled: Config = toml::from_str("[ui]\nsidebar_toggle_rows = 2").unwrap();
    assert_eq!(default.ui.sidebar_toggle_rows, 0);
    assert_eq!(enabled.ui.sidebar_toggle_rows, 2);
    for invalid in ["-1", "2.5", "'2'"] {
        assert!(
            toml::from_str::<Config>(&format!("[ui]\nsidebar_toggle_rows = {invalid}")).is_err()
        );
    }

    let mut state = state(0, false);
    for (config, invalid_sections, expected) in [
        (&default, &[][..], Rect::new(24, 27, 1, 1)),
        (&enabled, &[], Rect::new(0, 26, 25, 2)),
        (&default, &["ui".to_owned()], Rect::new(0, 26, 25, 2)),
        (&default, &[], Rect::new(24, 27, 1, 1)),
    ] {
        state
            .config
            .apply_live_config(config, &[], invalid_sections);
        render(&mut state, 28);
        assert_eq!(state.hits.sidebar_toggle, expected);
    }
}
