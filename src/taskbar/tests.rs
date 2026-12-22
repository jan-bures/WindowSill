use super::hotkeys::ShellHotkey;

#[test]
fn position_notifications_are_bounded_and_stop_after_convergence() {
    unsafe extern "C" {
        fn tb_position_due(last: u64, now: u64, cached: Rect, current: Rect, target: Rect) -> bool;
    }
    let target = Rect {
        x: -1920,
        y: 1036,
        right: 0,
        bottom: 1080,
    };
    let old = Rect { y: 1026, ..target };
    let due =
        |last, now, cached, current| unsafe { tb_position_due(last, now, cached, current, target) };
    assert!(!due(1000, 1249, old, old));
    assert!(due(1000, 1250, old, target));
    assert!(due(1000, 1250, target, old));
    let mut last = 1000;
    let mut attempts = Vec::new();
    for now in 1001..=2000 {
        if due(last, now, old, old) {
            attempts.push(now);
            last = now;
        }
    }
    assert_eq!(attempts, [1250, 1500, 1750, 2000]);
    for now in 2001..=12000 {
        assert!(!due(last, now, target, target));
    }
}

#[test]
fn unreserved_monitor_work_area_repairs_boundedly_and_stops_once_reserved() {
    unsafe extern "C" {
        fn tb_work_area_needs_repair(work: Rect, target: Rect, attempts: i32) -> bool;
    }
    let target = Rect {
        x: 0,
        y: 1026,
        right: 1920,
        bottom: 1080,
    };
    let unreserved = Rect {
        x: 0,
        y: 0,
        right: 1920,
        bottom: 1080,
    };
    let reserved = Rect {
        x: 0,
        y: 0,
        right: 1920,
        bottom: 1026,
    };
    let tighter = Rect {
        x: 0,
        y: 0,
        right: 1920,
        bottom: 980,
    };
    let needs = |work, attempts| unsafe { tb_work_area_needs_repair(work, target, attempts) };
    // Re-enabled monitor with wiped work area repairs up to the retry cap.
    for attempts in 0..5 {
        assert!(needs(unreserved, attempts));
    }
    assert!(!needs(unreserved, 5));
    // Converged or extra-reserved work area never triggers redundant repairs.
    assert!(!needs(reserved, 0));
    assert!(!needs(tighter, 0));
}

#[test]
fn start_resize_handles_snap_columns_and_clamp_height_on_every_edge() {
    use super::{StartResizeEdge::*, snap_start_resize};
    // Top edge changes height smoothly, clamping between MIN_HEIGHT and monitor work height.
    assert_eq!(
        snap_start_resize(Top, 6, 760., 99., -40., true, 1920., 1020.),
        (6, 800.)
    );
    assert_eq!(
        snap_start_resize(Top, 6, 760., 0., 500., true, 1920., 1020.),
        (6, board::MIN_HEIGHT)
    );
    assert_eq!(
        snap_start_resize(Top, 6, 760., 0., -600., true, 1920., 1020.),
        (6, 1020.)
    );
    // Left/Right edges track 1:1 on a centered menu (58 DIP outward = +116 DIP total = +1 col).
    assert_eq!(
        snap_start_resize(Right, 6, 760., 58., 0., true, 1920., 1020.),
        (7, 760.)
    );
    assert_eq!(
        snap_start_resize(Left, 6, 760., -58., 0., true, 1920., 1020.),
        (7, 760.)
    );
    assert_eq!(
        snap_start_resize(Right, 6, 760., -116., 0., true, 1920., 1020.),
        (4, 760.)
    );
    // Top-left and top-right corners adjust both width and height simultaneously.
    assert_eq!(
        snap_start_resize(TopLeft, 6, 760., -58., -30., false, 1920., 1020.),
        (7, 790.)
    );
    assert_eq!(
        snap_start_resize(TopRight, 6, 760., 58., 40., false, 1920., 1020.),
        (7, 720.)
    );
}

#[test]
fn normal_and_compact_strips_follow_each_monitors_physical_bottom() {
    unsafe extern "C" {
        fn tb_strip(bounds: Rect, work: Rect, dpi: u32, replace: bool, dip: i32) -> Rect;
    }
    let primary = Rect {
        x: 0,
        y: 0,
        right: 1920,
        bottom: 1080,
    };
    let secondary = Rect {
        x: -2560,
        y: -240,
        right: 0,
        bottom: 1200,
    };
    for bounds in [primary, secondary] {
        for (dpi, normal, compact) in [(96, 54, 44), (120, 68, 55), (144, 81, 66)] {
            let work = Rect {
                bottom: bounds.bottom - 48 * dpi as i32 / 96,
                ..bounds
            };
            for (dip, height) in [(54, normal), (44, compact), (54, normal)] {
                assert_eq!(
                    unsafe { tb_strip(bounds, work, dpi, true, dip) },
                    Rect {
                        y: bounds.bottom - height,
                        ..bounds
                    }
                );
            }
        }
    }
}

#[test]
fn native_replacement_ignores_the_explorer_reservation() {
    unsafe extern "C" {
        fn tb_strip(bounds: Rect, work: Rect, dpi: u32, replace: bool, dip: i32) -> Rect;
    }
    for dpi in [96, 120, 144, 192] {
        let bounds = Rect {
            x: -1920,
            y: -1080,
            right: 0,
            bottom: 0,
        };
        let work = Rect {
            bottom: -48,
            ..bounds
        };
        let m = Monitor {
            bounds,
            work,
            dpi,
            ..Default::default()
        };
        for size in [TaskbarSize::Normal, TaskbarSize::Compact] {
            let dip = size.metrics().strip_h;
            let bar = m.strip(dip);
            assert_eq!(
                unsafe { tb_strip(bounds, work, dpi, true, dip as i32) },
                bar
            );
            let alongside = unsafe { tb_strip(bounds, work, dpi, false, dip as i32) };
            assert_eq!(alongside.bottom, work.bottom);
            assert_eq!(alongside.height(), m.px(dip));
            for r in [bar, alongside] {
                assert_eq!(m.above(r, -960, (458., 687.)).bottom, r.y - m.px(4.));
                assert_eq!(m.start_bounds(r, (1044., 760.)).bottom, r.y - m.px(8.));
            }
        }
    }
}
use super::*;

#[test]
fn quick_settings_accepts_both_host_generations_and_dismisses_by_focus() {
    unsafe extern "C" {
        fn tb_quick_owner_name(name: *const u16) -> bool;
        fn tb_flyout_needs_toggle(quick: bool, retry: bool, foreground: bool) -> bool;
    }
    for (name, expected) in [
        ("ShellHost.exe", true),
        ("SHELLEXPERIENCEHOST.EXE", true),
        ("explorer.exe", false),
        ("OtherShellHost.exe", false),
    ] {
        let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        assert_eq!(unsafe { tb_quick_owner_name(wide.as_ptr()) }, expected);
    }
    for quick in [false, true] {
        for focused in [false, true] {
            assert_eq!(
                unsafe { tb_flyout_needs_toggle(quick, false, focused) },
                quick && !focused
            );
            assert!(unsafe { tb_flyout_needs_toggle(quick, true, focused) });
        }
    }
}

#[test]
fn dwm_aspect_fit_centers_and_clamps() {
    unsafe extern "C" {
        fn tb_dwm_fit_rect(sw: i32, sh: i32, slot: Rect, out: *mut Rect) -> bool;
    }
    let slot = Rect {
        x: -18,
        y: 36,
        right: 182,
        bottom: 156,
    };
    for (sw, sh, width, height) in [
        (1920, 1080, 200, 113),
        (1080, 1920, 68, 120),
        (8, 8, 120, 120),
        (5120, 1440, 200, 56),
        (200, 120, 200, 120),
        (i32::MAX, 1, 200, 1),
        (1, i32::MAX, 1, 120),
    ] {
        let mut r = Rect::default();
        assert!(unsafe { tb_dwm_fit_rect(sw, sh, slot, &mut r) });
        assert_eq!((r.width(), r.height()), (width, height));
        assert_eq!(r.x, slot.x + (slot.width() - width) / 2);
        assert_eq!(r.y, slot.y + (slot.height() - height) / 2);
        assert!(r.right <= slot.right && r.bottom <= slot.bottom);
    }
    for (w, h, r) in [
        (0, 1, slot),
        (1, 0, slot),
        (-1, 5, slot),
        (3, -1, slot),
        (4, 5, Rect::default()),
    ] {
        assert!(!unsafe { tb_dwm_fit_rect(w, h, r, &mut Rect::default()) });
    }
}

#[test]
fn preview_slots_match_popup_pixels_at_each_dpi() {
    for dpi in [96, 120, 144, 192] {
        let m = monitor(dpi);
        let layout = preview_slot_rects(448., dpi, 2, 48.);
        assert_eq!(layout.offset, 0.);
        assert_eq!(layout.cards.len(), 2);
        assert_eq!(layout.radius, m.px(6.));
        for (i, c) in layout.cards.iter().enumerate() {
            assert_eq!(
                c.thumb,
                Rect {
                    x: m.px(16. + 216. * i as f32),
                    y: m.px(36.),
                    right: m.px(216. + 216. * i as f32),
                    bottom: m.px(156.)
                }
            );
        }
        let layout = preview_slot_rects(448., dpi, 8, 324.);
        assert_eq!(
            layout.cards.iter().map(|c| c.index).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!((layout.clip.x, layout.clip.right), (m.px(8.), m.px(440.)));
        assert_eq!(layout.cards[0].thumb.x, m.px(-92.));
        assert_eq!(layout.cards[2].thumb.right, m.px(540.));
    }
}

#[test]
fn preview_scroll_clamps_after_group_shrinks() {
    let end = preview_slot_rects(448., 96, 5, 9999.);
    assert_eq!(end.offset, 648.);
    assert_eq!(end.cards[0].index, 3);
    assert_eq!(end.cards.last().unwrap().thumb.right, 432);
    let first = preview_slot_rects(448., 96, 1, end.offset);
    assert_eq!(first.offset, 0.);
    assert_eq!(first.cards.len(), 1);
    assert!(preview_slot_rects(448., 96, 0, 0.).cards.is_empty());
}

#[test]
fn live_preview_requires_exact_identity_even_when_minimized() {
    let mut p = Popup::new(Surface::Preview, 1, String::new());
    let mut w = Window {
        hwnd: 42,
        pid: 13,
        ..Default::default()
    };
    assert!(matches!(
        p.preview_slot(0, 0, &w, false),
        Preview::Fallback("Preview unavailable")
    ));
    p.live_dwm.insert((preview::slot_id(0, 0), (42, 13)));
    assert!(matches!(p.preview_slot(0, 0, &w, false), Preview::Live));
    w.is_minimized = true;
    assert!(matches!(p.preview_slot(0, 0, &w, false), Preview::Live));
    w.pid = 14;
    p.synthetic
        .insert((42, 14), Pixels::from_rgba(1, 1, vec![0, 0, 0, 255]));
    assert!(matches!(
        p.preview_slot(0, 0, &w, false),
        Preview::Fallback("Minimized")
    ));
    assert!(matches!(
        p.preview_slot(0, 0, &w, true),
        Preview::Synthetic(_)
    ));
    assert!(!p.set_sources(None, &[], &[], 96));
}

#[test]
fn popup_lifetime_bounds_dwm_state() {
    let mut s = State::new(Prefs::default(), true);
    for lock in [false, true] {
        let mut p = Popup::new(Surface::Preview, 1, String::new());
        p.live_dwm.insert((preview::slot_id(0, 0), (1, 2)));
        s.shell.popup = Some(p);
        if lock {
            s.on_session_lock();
        } else {
            s.shell.dismiss();
        }
        assert!(s.shell.popup.is_none());
        assert!(
            Popup::new(Surface::Preview, 1, String::new())
                .live_dwm
                .is_empty()
        );
    }
}

#[test]
fn v22_taskbar_defaults_and_ai_preferences_round_trip() {
    let mut fields = serde_json::json!({"taskbar_size":"Compact"});
    let mut prefs = TaskbarPrefs::read(fields.as_object_mut().unwrap()).unwrap();
    assert_eq!(prefs.size, TaskbarSize::Compact);
    assert!(!prefs.ai_usage_show_left);
    assert_eq!(prefs.ai_pill_style, AiPillStyle::Rings);
    prefs.ai_usage_show_left = true;
    prefs.ai_pill_style = AiPillStyle::ConcentricRings;
    prefs
        .ai_usage_selected
        .insert("Codex".into(), "5h Session".into());
    prefs.write(&mut fields);
    assert_eq!(
        TaskbarPrefs::read(fields.as_object_mut().unwrap()),
        Some(prefs.clone())
    );
    prefs.ai_pill_style = AiPillStyle::CompactText;
    prefs.write(&mut fields);
    assert_eq!(
        TaskbarPrefs::read(fields.as_object_mut().unwrap()),
        Some(prefs.clone())
    );
    prefs.reset_defaults();
    assert!(prefs.ai_usage_selected.is_empty());
    assert_eq!(prefs, TaskbarPrefs::default());
}

#[test]
fn v203_shell_default_and_explicit_opt_out_roundtrip() {
    let mut value = board::BoardState::default().json();
    let mut old = TaskbarPrefs::default();
    assert!(old.replace_shell);
    old.quick_settings_native = false;
    old.write(&mut value);
    value.as_object_mut().unwrap().remove("replace_shell");
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    std::fs::write(&path, value.to_string()).unwrap();
    let mut prefs = Prefs::load(Some(path.clone()));
    assert!(!prefs.damaged && prefs.prepare_catalog(&[], false));
    assert_eq!(prefs.taskbar, old);
    prefs.taskbar.replace_shell = false;
    assert!(prefs.save());
    assert_eq!(Prefs::load(Some(path)).taskbar, prefs.taskbar);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_focus_empty_start_and_notification_toggle() {
    let state = State::new(Prefs::default(), true);
    let mut rt = spec()
        .with_state(state)
        .headless_runtime((812., 780.), rune::Env::new(false, 1.));
    rt.frame(0.);
    let m = Monitor {
        id: 7,
        dpi: 96,
        ..Default::default()
    };
    let press = |rt: &mut rune::Runtime<State>, action| {
        rt.update(move |s, tx| s.shell_action(action, m, tx));
        rt.frame(0.016);
    };
    press(&mut rt, ShellHotkey::ToggleSearch);
    assert_eq!(rt.state.shell.open, Some(7));
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some("search"))
    );
    press(&mut rt, ShellHotkey::ToggleSearch);
    assert!(rt.state.shell.open.is_none());
    press(&mut rt, ShellHotkey::ToggleStart);
    press(&mut rt, ShellHotkey::ToggleSearch);
    assert_eq!(rt.state.shell.open, Some(7));
    press(&mut rt, ShellHotkey::ToggleNotifications);
    assert_eq!(
        rt.state.shell.popup.as_ref().unwrap().kind,
        Surface::Notifications
    );
    assert!(rt.state.shell.open.is_none());
    press(&mut rt, ShellHotkey::ToggleNotifications);
    assert!(rt.state.shell.popup.is_none());
}

#[test]
fn slot_zero_uses_pin_order_and_toggles_the_foreground_window() {
    let mut state = State::new(Prefs::default(), true);
    state.prefs.taskbar.toggle(r"C:\B.exe");
    state.shell.windows = vec![running(10, r"C:\A.exe", 1), running(20, r"C:\B.exe", 1)];
    let mut rt = spec()
        .with_state(state)
        .headless_runtime((812., 780.), rune::Env::new(false, 1.));
    for (foreground, minimized, expected) in [(false, false, 0), (true, false, 1), (true, true, 0)]
    {
        rt.update(move |s, tx| {
            s.shell.windows[1].is_foreground = foreground;
            s.shell.windows[1].is_minimized = minimized;
            s.shell_action(
                ShellHotkey::ActivateSlot(0),
                Monitor {
                    id: 1,
                    ..Default::default()
                },
                tx,
            );
        });
        assert_eq!(rt.state.shell.last_window_action, Some((20, expected)));
    }
}
fn app(path: &str) -> App {
    App::new(Entry {
        identity: path.into(),
        name: "Fixture".into(),
        path: String::new(),
        kind: 0,
        aliases: vec![],
    })
}
fn running(hwnd: u64, path: &str, monitor_id: u64) -> Window {
    Window {
        hwnd,
        pid: 1,
        exe_path: path.into(),
        monitor_id,
        ..Default::default()
    }
}
#[test]
fn pinned_first_then_grouped_windows() {
    let apps = [app("C:\\A.exe\n"), app("B!App")];
    let mut prefs = TaskbarPrefs::default();
    prefs.toggle(&apps[1].key);
    prefs.toggle(&apps[0].key);
    let list = groups(
        &apps,
        &[
            running(1, "C:\\Z.exe", 1),
            running(2, "c:\\a.EXE", 2),
            running(3, "D:\\A.exe", 1),
            Window {
                aumid: Some("b!app".into()),
                ..running(4, "C:\\Host.exe", 1)
            },
        ],
        &prefs,
        &[],
        1,
    );
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].windows[0].hwnd, 4);
    assert_eq!(list[1].windows.len(), 2);
    assert!(!list[2].pinned);
}
#[test]
fn each_screen_filters_windows_but_keeps_all_pins() {
    let mut prefs = TaskbarPrefs::default();
    prefs.toggle("C:\\a.exe");
    let ws = [running(1, "C:\\a.exe", 1), running(2, "C:\\b.exe", 2)];
    for id in [1, 2] {
        assert_eq!(groups(&[], &ws, &prefs, &[], id).len(), 2)
    }
    prefs.taskbar_monitor_mode = TaskbarMonitorMode::ActiveMonitorOnly;
    assert_eq!(groups(&[], &ws, &prefs, &[], 1).len(), 1);
    let second = groups(&[], &ws, &prefs, &[], 2);
    assert!(second[0].windows.is_empty() && second[0].pinned);
    assert_eq!(second[1].windows[0].hwnd, 2);
}
#[test]
fn legacy_board_defaults_and_pin_drag_round_trip() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    std::fs::write(&path, board::BoardState::default().json().to_string()).unwrap();
    let mut p = Prefs::load(Some(path.clone()));
    assert!(!p.damaged);
    assert_eq!(p.taskbar, TaskbarPrefs::default());
    let apps = [app("a.exe"), app("b.exe"), app("c.exe")];
    assert!(p.prepare(&apps));
    let keys = apps.each_ref().map(|a| a.key.clone());
    for key in &keys {
        p.taskbar.toggle(key);
    }
    let slots = groups(&apps, &[], &p.taskbar, &[], 1);
    reorder(&mut p.taskbar, &mut vec![], slots, 2, 0);
    p.taskbar.toggle(&keys[0]);
    p.taskbar.toggle_widget(TaskbarModule::NowPlaying);
    p.taskbar.layout.set_separate_preset();
    p.taskbar.taskbar_monitor_mode = TaskbarMonitorMode::ActiveMonitorOnly;
    assert!(p.save());
    let read = Prefs::load(Some(path));
    assert_eq!(read.taskbar, p.taskbar);
    assert_eq!(
        read.taskbar.taskbar_pins,
        [keys[2].clone(), keys[1].clone()]
    );
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn running_reorder_and_drag_into_pins() {
    let mut p = TaskbarPrefs::default();
    p.toggle("C:\\one.exe");
    let ws = [running(1, "C:\\two.exe", 1), running(2, "C:\\three.exe", 1)];
    let mut order = vec![];
    let slots = groups(&[], &ws, &p, &order, 1);
    reorder(&mut p, &mut order, slots, 2, 1);
    let slots = groups(&[], &ws, &p, &order, 1);
    assert_eq!(slots[1].windows[0].hwnd, 2);
    reorder(&mut p, &mut order, slots, 1, 0);
    assert_eq!(p.taskbar_pins[0], "C:\\three.exe");
}
fn monitor(dpi: u32) -> Monitor {
    Monitor {
        dpi,
        bounds: Rect {
            x: -1920,
            y: -200,
            right: 0,
            bottom: 880,
        },
        work: Rect {
            x: -1880,
            y: -200,
            right: 0,
            bottom: 808,
        },
        ..Default::default()
    }
}
#[test]
fn physical_appbar_dpi_and_origin() {
    for (dpi, h) in [(96, 54), (120, 68), (144, 81), (192, 108)] {
        let r = monitor(dpi).strip(TaskbarSize::Normal.metrics().strip_h);
        assert_eq!(
            (r.x, r.width(), r.bottom, r.height()),
            (-1920, 1920, 880, h)
        );
    }
}
#[test]
fn closing_start_clears_alpha_at_rest() {
    let mut rt = crate::spec()
        .with_state(State::new(Prefs::load(None), true))
        .headless_runtime((812., 720.), rune::Env::new(false, 1.));
    rt.update(|s, tx| {
        let shell = &mut s.shell;
        let before = Instant::now() - Duration::from_secs(1);
        shell.start_anim.open(before, 1, shell.dock, false);
        shell.start_anim.close(before, 1, shell.dock, true);
        shell.start_alpha = Some(0.01);
        assert!(shell.animate_start(tx));
        assert_eq!(shell.start_anim, StartAnim::Closed);
        assert_eq!(shell.start_alpha, None);
        assert!(!shell.animate_start(tx));
        shell.open = Some(1);
        shell.start_anim.open(before, 1, shell.dock, false);
        shell.start_alpha = Some(1.);
        shell.hide_start();
        assert_eq!((shell.open, shell.start_alpha), (None, None));
    });
}
#[test]
fn native_tray_finishes_start_close_and_clears_the_previous_popup() {
    let mut shell = Shell::default();
    let now = Instant::now();
    shell.start_anim.open(now, 1, shell.dock, false);
    shell.start_anim.close(now, 1, shell.dock, true);
    shell.start_alpha = Some(0.7);
    shell.popup = Some(Popup::new(Surface::Notifications, 1, String::new()));
    shell.blurred = Some((Surface::Overflow, 1, now));
    shell.prepare_native_tray();
    assert_eq!(shell.start_anim, StartAnim::Closed);
    assert!(shell.start_alpha.is_none() && shell.open.is_none());
    assert!(shell.popup.is_none() && shell.blurred.is_none());
}

#[test]
fn start_card_clears_negotiated_bar_during_slide() {
    for dpi in [96, 120, 144, 168, 192] {
        let m = monitor(dpi);
        let bar = Rect {
            y: 680,
            ..m.strip(TaskbarSize::Normal.metrics().strip_h)
        };
        let r = m.start_bounds(bar, (1044., 850.));
        assert!(r.y >= m.work.y && r.x >= m.work.x && r.right <= m.work.right);
        assert_eq!(r.bottom, bar.y - m.px(8.));
        assert!(r.height() <= r.bottom - m.work.y);
        assert_eq!(m.above(bar, 0, (348., 148.)).bottom, bar.y - m.px(4.));
    }
}
#[test]
fn centered_above_negotiated_bar_and_clamped() {
    let m = monitor(144);
    let bar = Rect {
        y: 720,
        bottom: 801,
        ..m.strip(TaskbarSize::Normal.metrics().strip_h)
    };
    let r = m.above(bar, -960, (812., 440.));
    assert_eq!(r.x + r.width() / 2, -960);
    assert_eq!(r.bottom, 714);
    let big = m.above(bar, -50, (1600., 1000.));
    assert_eq!((big.x, big.y, big.right), (-1880, -200, 0));
}
#[test]
fn fullscreen_drop_and_restore_is_monitor_local() {
    unsafe extern "C" {
        fn tb_covered(r: Rect, bounds: Rect, visible: bool) -> bool;
        fn tb_bar_lowered(covered: bool, shell_active: bool) -> bool;
    }
    let m = monitor(96);
    let other = Rect {
        x: 0,
        right: 1920,
        ..m.bounds
    };
    unsafe {
        assert!(tb_covered(m.bounds, m.bounds, true));
        assert!(!tb_covered(m.bounds, other, true));
        assert!(!tb_covered(m.work, m.bounds, true));
        assert!(!tb_covered(m.bounds, m.bounds, false));
        // A fullscreen window lowers the bar unless a shell surface is active on that monitor.
        assert!(tb_bar_lowered(true, false));
        assert!(!tb_bar_lowered(true, true));
        assert!(!tb_bar_lowered(false, false));
        assert!(!tb_bar_lowered(false, true));
    }
}
#[test]
fn shell_surfaces_keep_only_their_monitor_bar_raised_over_fullscreen() {
    let mut shell = Shell::default();
    let now = Instant::now();
    assert!(shell.active_bar_monitors().is_empty());

    // Pressing Win opens Start on monitor 7, raising monitor 7's taskbar.
    shell.position_start(7, (1044., 760.), false);
    assert_eq!(shell.active_bar_monitors(), vec![7]);

    // While Start's closing animation is still running, keep monitor 7's bar visible.
    shell.open = None;
    shell.start_anim.open(now, 7, shell.dock, false);
    shell.start_anim.close(now, 7, shell.dock, true);
    assert_eq!(shell.active_bar_monitors(), vec![7]);

    // Once Start finishes hiding, monitor 7 is released back to fullscreen detection.
    shell.start_anim = StartAnim::Closed;
    shell.finish_hide();
    assert!(shell.active_bar_monitors().is_empty());

    // Flyouts and pending native tray launches keep only their monitor raised.
    shell.popup = Some(Popup::new(Surface::Notifications, 9, String::new()));
    assert_eq!(shell.active_bar_monitors(), vec![9]);
    shell.dismiss();
    assert!(shell.active_bar_monitors().is_empty());

    shell.serial = 4;
    shell.native_pending = Some((4, 11));
    assert_eq!(shell.active_bar_monitors(), vec![11]);
    // A newer serial automatically invalidates a stale pending native launch.
    shell.serial = 5;
    assert!(shell.active_bar_monitors().is_empty());
}
#[test]
fn invalid_activation_targets_are_not_pins() {
    for s in [
        "https://example.invalid",
        "\\\\server\\app.exe",
        "..\\app.exe",
        "C:\\file.cmd",
        "C:\\x.exe -q",
    ] {
        assert!(!local_exe(s));
        let mut p = TaskbarPrefs::default();
        p.toggle(s);
        assert!(p.taskbar_pins.is_empty());
    }
}

#[test]
fn widget_preferences_upgrade_and_customize() {
    use TaskbarModule::*;
    let mut old = serde_json::json!({"taskbar_pins":["C:\\Tools\\editor.exe"],"taskbar_monitor_mode":"ActiveMonitorOnly","taskbar_widgets":["Weather","Phone"]});
    let mut p = TaskbarPrefs::read(old.as_object_mut().unwrap()).unwrap();
    assert_eq!(p.layout.left, [vec![Weather, Phone]]);
    assert_eq!(p.layout.grouping_mode(), PillGrouping::Grouped);
    p.toggle_widget(AiUsage);
    p.move_widget(AiUsage, -1);
    p.move_widget(Weather, -1);
    p.move_widget(Phone, 1);
    assert_eq!(p.layout.left, [vec![Weather, AiUsage, Phone]]);
    p.toggle_widget(Phone);
    p.toggle_widget(Weather);
    p.toggle_widget(AiUsage);
    p.layout.set_separate_preset();
    p.write(&mut old);
    assert_eq!(old["taskbar_widgets"], serde_json::json!([]));
    assert_eq!(old["left_pill_separate"], true);
    assert_eq!(p, TaskbarPrefs::read(old.as_object_mut().unwrap()).unwrap());
    assert_eq!(p.taskbar_pins, ["C:\\Tools\\editor.exe"]);
    assert_eq!(
        p.taskbar_monitor_mode,
        TaskbarMonitorMode::ActiveMonitorOnly
    );
}

#[test]
fn every_module_moves_across_zones_and_resets() {
    let mut p = TaskbarPrefs::default();
    for m in TaskbarModule::ALL {
        for z in Section::ALL {
            p.layout.insert(m, z, 0);
            assert_eq!(p.layout.locate(m), Some((z, 0, 0)));
            p.layout.insert(m, z, usize::MAX);
            assert_eq!(p.layout.zone(z).iter().flatten().last(), Some(&m));
            assert_eq!(
                Section::ALL
                    .iter()
                    .map(|&z| p.layout.zone(z).iter().flatten().count())
                    .sum::<usize>(),
                10
            );
        }
    }
    assert!(p.layout.center.is_empty() && p.layout.left.is_empty());
    p.layout.insert(TaskbarModule::Clock, Section::Center, 0);
    p.reset_layout();
    assert_eq!(p.layout, TaskbarLayout::default());
}
#[test]
fn v17_saved_board_migrates_without_reenabling_hidden_widgets() {
    use TaskbarModule::*;
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut value = board::BoardState::default().json();
    value["taskbar_widgets"] = serde_json::json!(["Phone", "Weather", "Phone"]);
    value["taskbar_pins"] = serde_json::json!(["C:\\Tools\\editor.exe"]);
    value["left_pill_separate"] = serde_json::json!(true);
    value["taskbar_monitor_mode"] = serde_json::json!("ActiveMonitorOnly");
    std::fs::write(&path, value.to_string()).unwrap();
    let mut prefs = Prefs::load(Some(path.clone()));
    assert!(!prefs.damaged);
    assert!(prefs.prepare_catalog(&[], false));
    let p = &mut prefs.taskbar;
    assert_eq!(p.layout.left, [vec![Phone], vec![Weather]]);
    assert_eq!(p.layout.center, [vec![Apps]]);
    assert_eq!(
        p.layout.right,
        [Overflow, Input, QuickStatus, Clock, Notifications].map(|m| vec![m])
    );
    assert_eq!(p.taskbar_pins, ["C:\\Tools\\editor.exe"]);
    assert_eq!(p.layout.grouping_mode(), PillGrouping::Separate);
    assert_eq!(
        p.taskbar_monitor_mode,
        TaskbarMonitorMode::ActiveMonitorOnly
    );
    p.layout.insert(Clock, Section::Left, 1);
    p.module_visibility
        .insert(Clock, ModuleVisibility::Monitors(vec![17, 18]));
    p.clock.show_date = false;
    p.touch_keyboard = InputAccessoryMode::Always;
    p.pen_ink = InputAccessoryMode::Never;
    assert!(prefs.save());
    assert_eq!(Prefs::load(Some(path)).taskbar, prefs.taskbar);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn monitor_selection_is_independent_of_window_mode() {
    use ModuleVisibility::*;
    let mut p = TaskbarPrefs::default();
    let primary = Monitor {
        id: 57,
        primary: 1,
        ..Default::default()
    };
    let secondary = Monitor {
        id: 72,
        ..Default::default()
    };
    for (mode, expected) in [
        (AllMonitors, [true, true]),
        (PrimaryOnly, [true, false]),
        (Monitors(vec![72]), [false, true]),
        (Monitors(vec![]), [false, false]),
    ] {
        p.module_visibility.insert(TaskbarModule::Apps, mode);
        assert_eq!(
            [primary, secondary].map(|m| p.is_visible_on(TaskbarModule::Apps, &m)),
            expected
        );
        assert!(p.is_visible_on(TaskbarModule::Weather, &secondary));
    }
}
#[test]
fn clock_formats_and_cadence() {
    let mut c = ClockPrefs::default();
    let now = [14, 38, 16, 12, 2026];
    assert_eq!(
        c.lines(now, 22),
        ("14:38".into(), Some("16.12.2026".into()))
    );
    assert_eq!((c.interval(false), c.interval(true)), (60, 1));
    c.show_seconds = true;
    c.show_year = false;
    assert_eq!(c.interval(false), 1);
    assert_eq!(c.lines(now, 22), ("14:38:22".into(), Some("16.12.".into())));
    c.use_24h = false;
    c.show_date = false;
    assert_eq!(c.lines(now, 22), ("2:38:22 PM".into(), None));
    c.show_seconds = false;
    assert_eq!(c.lines(now, 22).0, "2:38 PM");
    assert_eq!(c.lines([0, 5, 1, 1, 2026], 0).0, "12:05 AM");
    assert_eq!(c.lines([12, 5, 1, 1, 2026], 0).0, "12:05 PM");
}
#[test]
fn accessory_modes_and_layout_metadata() {
    use InputAccessoryMode::*;
    for signal in [false, true] {
        assert_eq!(Auto.visible(signal), signal);
        assert!(Always.visible(signal));
        assert!(!Never.visible(signal));
    }
    let r = right::Right::fixture();
    assert_eq!(
        r.controls.layouts[1].metadata(),
        ("CES", "Čeština", "České")
    );
    assert_eq!(
        r.controls.layouts[0].metadata(),
        (
            "ENG",
            "Angličtina (Spojené státy)",
            "Anglické (Spojené státy)"
        )
    );
    assert_eq!(right::Choice::default().metadata().0, "IME");
}

#[test]
fn v18_state_defaults_and_tray_preferences_round_trip() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut value = board::BoardState::default().json();
    TaskbarPrefs::default().write(&mut value);
    for field in [
        "quick_settings_native",
        "notifications_native",
        "systray_native",
        "input_switcher_native",
        "tray_promoted",
        "tray_demoted",
    ] {
        value.as_object_mut().unwrap().remove(field);
    }
    value["clock"]["show_seconds"] = true.into();
    std::fs::write(&path, value.to_string()).unwrap();
    let mut prefs = Prefs::load(Some(path.clone()));
    assert!(!prefs.damaged && prefs.prepare_catalog(&[], false));
    let p = &mut prefs.taskbar;
    assert!(
        p.clock.show_seconds
            && p.quick_settings_native
            && p.notifications_native
            && p.systray_native
    );
    assert!(p.tray_promoted.is_empty() && p.tray_demoted.is_empty());
    p.quick_settings_native = false;
    p.notifications_native = false;
    p.systray_native = false;
    assert!(!p.input_switcher_native);
    p.input_switcher_native = true;
    p.set_promoted("onedrive", true);
    p.set_promoted("microphone", false);
    assert!(prefs.save());
    assert_eq!(Prefs::load(Some(path)).taskbar, prefs.taskbar);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_reset_restores_native_overflow_without_losing_tray_overrides() {
    let mut p = TaskbarPrefs::default();
    assert!(p.systray_native);
    p.systray_native = false;
    p.set_promoted("mail", true);
    p.reset_layout();
    assert!(!p.systray_native);
    p.reset_defaults();
    assert!(p.systray_native && p.quick_settings_native && p.notifications_native);
    assert_eq!(p.tray_promoted, ["mail"]);
}

#[test]
fn explicit_tray_choices_override_explorer_and_attention() {
    use right::TrayItem;
    for item in [
        TrayItem::new("Windows Update pending", false),
        TrayItem::new("Microphone in use", false),
        TrayItem::new("Location in use", false),
        TrayItem::new("Security", true),
    ] {
        let mut p = TaskbarPrefs::default();
        assert!(item.promoted(&p));
        assert_eq!(item.urgent, item.key != "security");
        p.set_promoted(&item.key, false);
        assert!(!item.promoted(&p));
        p.set_promoted(&item.key, true);
        assert!(item.promoted(&p) && p.tray_demoted.is_empty());
        p.tray_demoted.push(item.key.clone());
        assert!(item.promoted(&p));
        p.set_promoted(&item.key, false);
        assert!(p.tray_promoted.is_empty() && !item.promoted(&p));
    }
    let item = TrayItem::new("OneDrive\nUp to date", false);
    let mut p = TaskbarPrefs::default();
    assert!(!item.promoted(&p));
    p.set_promoted(&item.key, true);
    assert!(TrayItem::new(" ONEDRIVE - syncing", false).promoted(&p));
}

#[test]
fn taskbar_size_v21_migration_and_defaults() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut value = board::BoardState::default().json();
    let mut legacy = TaskbarPrefs::default();
    legacy.replace_shell = false;
    legacy.clock.show_year = false;
    legacy.set_promoted("mail", true);
    legacy.write(&mut value);
    value.as_object_mut().unwrap().remove("taskbar_size");
    std::fs::write(&path, value.to_string()).unwrap();
    let mut prefs = Prefs::load(Some(path.clone()));
    assert!(!prefs.damaged);
    assert_eq!(prefs.taskbar, legacy);
    assert_eq!(prefs.taskbar.size, TaskbarSize::Normal);
    assert!(prefs.prepare_catalog(&[], false));
    for size in [TaskbarSize::Compact, TaskbarSize::Normal] {
        prefs.taskbar.size = size;
        assert!(prefs.save());
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["taskbar_size"], format!("{size:?}"));
        assert_eq!(Prefs::load(Some(path.clone())).taskbar, prefs.taskbar);
    }
    prefs.taskbar.size = TaskbarSize::Compact;
    prefs.taskbar.reset_defaults();
    assert_eq!(prefs.taskbar, legacy);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn flat_and_nested_pill_migration() {
    use TaskbarModule::*;
    for separate in [false, true] {
        let mut v = serde_json::json!({"layout":{"left":["Weather","Phone","Weather"],"center":["Apps","Phone"],"right":[]},"left_pill_separate":separate});
        let p = TaskbarPrefs::read(v.as_object_mut().unwrap()).unwrap();
        assert_eq!(
            p.layout.left,
            if separate {
                vec![vec![Weather], vec![Phone]]
            } else {
                vec![vec![Weather, Phone]]
            }
        );
        assert_eq!(p.layout.center, [vec![Apps]]);
        assert!(p.layout.right.is_empty());
    }
    let mut v = serde_json::json!({"taskbar_layout":{"left":[[],["Phone","Weather"],["Weather"],["AiUsage"]],"center":[["Apps"]],"right":[["Phone"],[]]},"left_pill_separate":true});
    let p = TaskbarPrefs::read(v.as_object_mut().unwrap()).unwrap();
    assert_eq!(p.layout.left, [vec![Phone, Weather], vec![AiUsage]]);
    assert_eq!(p.layout.grouping_mode(), PillGrouping::Custom);
    assert!(p.layout.right.is_empty());
    p.write(&mut v);
    assert_eq!(TaskbarPrefs::read(v.as_object_mut().unwrap()).unwrap(), p);
}
#[test]
fn split_merge_reorder_and_prune() {
    use Section::*;
    use TaskbarModule::*;
    let mut a = TaskbarLayout::default();
    assert_eq!(
        a.right,
        [vec![
            Overflow,
            Input,
            QuickStatus,
            Clock,
            Phone,
            Notifications
        ]]
    );
    a.split_pill(AiUsage);
    a.split_pill(NowPlaying);
    assert_eq!(a.left, [vec![Weather], vec![NowPlaying], vec![AiUsage]]);
    a.insert_into_pill(NowPlaying, Left, 2, 1);
    assert_eq!(a.left[1], [AiUsage, NowPlaying]);
    a.merge_with_prev(AiUsage);
    assert_eq!(a.left[0], [Weather, AiUsage, NowPlaying]);
    a.set_separate_preset();
    assert_eq!(a.grouping_mode(), PillGrouping::Separate);
    a.merge_with_next(Weather);
    assert_eq!(a.left[0], [Weather, AiUsage]);
    a.set_grouped_preset();
    assert_eq!(a, TaskbarLayout::default());
    a.insert_new_pill(Apps, Left, 0);
    assert!(a.center.is_empty());
    a.hide(Apps);
    assert_eq!(a.left.len(), 1);
}

#[test]
fn separate_start_cards_match_physical_edges_and_phone_gap() {
    for dpi in [96, 120, 144, 168, 192] {
        let mut m = monitor(dpi);
        m.work.x = -4000;
        m.work.right = 0;
        let bar = Rect {
            x: -4000,
            right: 0,
            y: 900,
            bottom: 1000,
        };
        let width = board::window_client_width(board::MIN_MEDIUM, true);
        let (start, phone) = m.start_cards(bar, (width, 600.), true);
        let phone = phone.unwrap();
        assert_eq!(phone.x - start.right, m.px(12.));
        assert_eq!(phone.width(), m.px(board::PHONE_PANEL_W));
        assert_eq!((phone.y, phone.bottom), (start.y, start.bottom));
        assert_eq!(phone.right - start.x, m.px(width - 32.));
        assert_eq!(start.bottom, bar.y - m.px(8.));
        m.work.x = -300;
        assert!(m.start_cards(bar, (width, 600.), true).1.is_none());
    }
}
#[test]
fn headless_material_never_activates() {
    let mut s = State::new(Prefs::default(), true);
    s.shell.enabled = true;
    assert!(!s.acrylic() && !s.split_start());
    assert!(!unsafe { desktop::tb_transparency() });
}
#[test]
fn explorer_window_ignores_sdk_folder_shortcut_and_matches_explorer_aumid() {
    let sdk = catalog::App::new(windows::Entry {
        aliases: vec![],
        kind: 1,
        name: "Windows Software Development Kit".into(),
        path: r"C:\ProgramData\Start\Windows Software Development Kit.lnk".into(),
        identity: "C:\\Windows\\explorer.exe\n\"C:\\Program Files (x86)\\Windows Kits\\10\\\""
            .into(),
    });
    let explorer_app = catalog::App::new(windows::Entry {
        aliases: vec![],
        kind: 2,
        name: "File Explorer".into(),
        path: "Microsoft.Windows.Explorer".into(),
        identity: "Microsoft.Windows.Explorer".into(),
    });
    let win = Window {
        hwnd: 42,
        pid: 100,
        monitor_id: 1,
        title: "Home - File Explorer".into(),
        exe_path: r"C:\Windows\explorer.exe".into(),
        aumid: Some("Microsoft.Windows.Explorer".into()),
        ..Default::default()
    };
    let prefs = TaskbarPrefs::default();
    let apps = [sdk, explorer_app];
    let without_shell_app = groups(&apps[..1], std::slice::from_ref(&win), &prefs, &[], 1);
    assert_eq!(without_shell_app.len(), 1);
    assert_eq!(without_shell_app[0].app, None);
    assert_eq!(without_shell_app[0].key, "Microsoft.Windows.Explorer");

    let with_shell_app = groups(&apps, &[win], &prefs, &[], 1);
    assert_eq!(with_shell_app.len(), 1);
    assert_eq!(with_shell_app[0].app, Some(1));
}
#[test]
fn distinct_edge_profile_aumids_stay_separate_like_native_taskbar() {
    let mut edge = catalog::App::new(windows::Entry {
        aliases: vec![],
        kind: 1,
        name: "Microsoft Edge".into(),
        path: r"C:\ProgramData\Start\Microsoft Edge.lnk".into(),
        identity: r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(),
    });
    edge.aumid = Some("MSEdge".into());
    let mut prefs = TaskbarPrefs::default();
    prefs.taskbar_pins.push(edge.key.clone());
    let p1 = Window {
        hwnd: 1,
        pid: 10,
        monitor_id: 1,
        title: "Profile 1".into(),
        exe_path: r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(),
        aumid: Some("MSEdge".into()),
        ..Default::default()
    };
    let p2_a = Window {
        hwnd: 2,
        pid: 10,
        monitor_id: 1,
        title: "Profile 2 - Tab A".into(),
        exe_path: r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(),
        aumid: Some("MSEdge.UserData.Profile4".into()),
        ..Default::default()
    };
    let p2_b = Window {
        hwnd: 3,
        pid: 10,
        monitor_id: 1,
        title: "Profile 2 - Tab B".into(),
        exe_path: r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(),
        aumid: Some("MSEdge.UserData.Profile4".into()),
        ..Default::default()
    };
    let list = groups(&[edge], &[p1, p2_a, p2_b], &prefs, &[], 1);
    assert_eq!(list.len(), 2);
    assert!(list[0].pinned && list[0].app == Some(0) && list[0].windows.len() == 1);
    assert!(
        !list[1].pinned
            && list[1].app.is_none()
            && list[1].key == "MSEdge.UserData.Profile4"
            && list[1].windows.len() == 2
    );
}

#[test]
fn secondary_tile_aumid_can_pin_persist_group_and_display_shell_name() {
    let tile = "MicrosoftCorporationII.Windows365_8wekyb3d8bbwe!Windows365:da65eb6c-dd06-4892-ba91-67671a6820a5";
    assert!(shell_aumid(tile));
    assert!(pinnable_key(tile));
    for bad in [
        "",
        "window:123",
        "NoBangHere",
        "!MissingFamily",
        "MissingApp!",
        "Pkg!App\\..\\evil",
        "Pkg!App/bad",
        "Pkg!App with space",
        "Pkg!App\"quote",
    ] {
        assert!(!shell_aumid(bad), "should reject {bad:?}");
    }

    let mut prefs = Prefs::default();
    prefs.taskbar.toggle(tile);
    assert_eq!(prefs.taskbar.taskbar_pins, vec![tile.to_owned()]);
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut stored = Prefs::load(Some(path.clone()));
    assert!(stored.prepare_catalog(&[], false));
    stored.taskbar.toggle(tile);
    assert!(stored.save());
    let reloaded = Prefs::load(Some(path));
    assert_eq!(reloaded.taskbar.taskbar_pins, vec![tile.to_owned()]);
    std::fs::remove_dir_all(dir).unwrap();

    // Live msrdc window with that secondary-tile AUMID attaches to the pinned slot.
    let w = Window {
        hwnd: 901,
        pid: 42,
        monitor_id: 1,
        title: "testdevbox".into(),
        exe_path: r"C:\Program Files\WindowsApps\MicrosoftCorporationII.Windows365_2.0.1750.0_x64__8wekyb3d8bbwe\msrdc\msrdc.exe".into(),
        aumid: Some(tile.into()),
        ..Default::default()
    };
    let list = groups(&[], &[w.clone()], &reloaded.taskbar, &[], 1);
    assert_eq!(list.len(), 1);
    assert!(list[0].pinned && list[0].key == tile && list[0].windows.len() == 1);

    let mut s = State::new(reloaded, true);
    s.shell
        .pin_names
        .insert(tile.to_ascii_lowercase(), "testdevbox".into());
    assert_eq!(list[0].name(&s), "testdevbox");

    // Dragging an unpinned secondary-tile window into the pinned region pins it.
    let mut drag_prefs = TaskbarPrefs::default();
    drag_prefs.toggle(r"C:\Apps\Alpha.exe");
    let unpinned_list = groups(&[], &[w], &drag_prefs, &[], 1);
    assert_eq!(unpinned_list.len(), 2);
    assert!(!unpinned_list[1].pinned);
    let mut order = Vec::new();
    reorder(&mut drag_prefs, &mut order, unpinned_list, 1, 0);
    assert_eq!(
        drag_prefs.taskbar_pins,
        vec![tile.to_owned(), r"C:\Apps\Alpha.exe".to_owned()]
    );
}

#[test]
fn notification_clip_geometry_excludes_calendar_and_scales_with_dpi() {
    unsafe extern "C" {
        fn tb_compute_notification_clip(
            wr: Rect,
            notif: Rect,
            cal: Rect,
            monitor_right: i32,
            bar_top: i32,
            work_top: i32,
            dpi: i32,
            out_clip_bottom: *mut i32,
            out_x: *mut i32,
            out_y: *mut i32,
        ) -> bool;
    }
    let (mut clip_b, mut x, mut y) = (0, 0, 0);
    // 96 DPI (100%): 1920x1080 primary monitor, taskbar top at 1026
    let ok = unsafe {
        tb_compute_notification_clip(
            Rect {
                x: 1560,
                y: 0,
                right: 1920,
                bottom: 1080,
            },
            Rect {
                x: 1572,
                y: 8,
                right: 1908,
                bottom: 601,
            },
            Rect {
                x: 1572,
                y: 613,
                right: 1908,
                bottom: 1068,
            },
            1920,
            1026,
            0,
            96,
            &mut clip_b,
            &mut x,
            &mut y,
        )
    };
    assert!(ok);
    assert_eq!(clip_b, 607);
    assert!(clip_b < 613); // strictly above CalendarCenterGrid
    assert_eq!(x, 1560);
    assert_eq!(y, 415); // notif bottom lands at 415 + 601 = 1016 (10px above bar_top 1026)

    // 144 DPI (150%): scaled gaps & negative-X secondary monitor
    let ok2 = unsafe {
        tb_compute_notification_clip(
            Rect {
                x: 1560,
                y: 0,
                right: 2100,
                bottom: 1440,
            },
            Rect {
                x: 1578,
                y: 12,
                right: 2082,
                bottom: 850,
            },
            Rect {
                x: 1578,
                y: 868,
                right: 2082,
                bottom: 1420,
            },
            0,
            1359,
            0,
            144,
            &mut clip_b,
            &mut x,
            &mut y,
        )
    };
    assert!(ok2);
    assert_eq!(clip_b, 859); // 850 + 9 (6 * 1.5)
    assert!(clip_b < 868);
    assert_eq!(x, -540);
    assert_eq!(y, 494); // (1359 - 15) - 850

    // Short screen top-clamping: tall notification panel must not clip above work_top
    let ok3 = unsafe {
        tb_compute_notification_clip(
            Rect {
                x: 1560,
                y: 0,
                right: 1920,
                bottom: 720,
            },
            Rect {
                x: 1572,
                y: 8,
                right: 1908,
                bottom: 690,
            },
            Rect {
                x: 1572,
                y: 700,
                right: 1908,
                bottom: 720,
            },
            1920,
            666,
            0,
            96,
            &mut clip_b,
            &mut x,
            &mut y,
        )
    };
    assert!(ok3);
    assert!(clip_b < 700);
    assert_eq!(y + 8, 4); // clamped to work_top + 4px
}

#[test]
fn notification_badge_color_defaults_red_persists_resets_and_renders_both_surfaces() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");

    // Existing profile without `notification_badge_color` keeps Fluent Red default.
    let mut value = board::BoardState::default().json();
    TaskbarPrefs::default().write(&mut value);
    value
        .as_object_mut()
        .unwrap()
        .remove("notification_badge_color");
    std::fs::write(&path, value.to_string()).unwrap();
    let mut prefs = Prefs::load(Some(path.clone()));
    assert!(!prefs.damaged && prefs.prepare_catalog(&[], false));
    assert_eq!(
        prefs.taskbar.notification_badge_color,
        NotificationBadgeColor::Red
    );

    // Selecting another color persists cleanly across reload.
    prefs.taskbar.notification_badge_color = NotificationBadgeColor::Purple;
    assert!(prefs.save());
    let reloaded = Prefs::load(Some(path.clone()));
    assert_eq!(
        reloaded.taskbar.notification_badge_color,
        NotificationBadgeColor::Purple
    );

    // Reset restores Red default.
    let mut reset = reloaded;
    assert!(reset.prepare_catalog(&[], false));
    reset.taskbar.reset_defaults();
    assert_eq!(
        reset.taskbar.notification_badge_color,
        NotificationBadgeColor::Red
    );
    assert!(reset.save());
    assert_eq!(
        Prefs::load(Some(path)).taskbar.notification_badge_color,
        NotificationBadgeColor::Red
    );
    std::fs::remove_dir_all(dir).unwrap();

    // Both taskbar app badge and taskbar bell badge render and respect zero/DND states.
    let mut s = State::new(Prefs::default(), true);
    s.shell.right.app_badges.insert(
        "com.squirrel.discord.discord".into(),
        attention::Mark::Count(3),
    );
    s.shell.windows.push(Window {
        hwnd: 77,
        pid: 7,
        monitor_id: 1,
        title: "Discord".into(),
        exe_path: r"C:\Apps\Discord.exe".into(),
        aumid: Some("com.squirrel.Discord.Discord".into()),
        ..Default::default()
    });
    s.shell.right = right::Right::fixture();
    s.shell.right.app_badges.insert(
        "com.squirrel.discord.discord".into(),
        attention::Mark::Count(3),
    );
    let phone_card = crate::phone_card::synthetic();
    assert_eq!(phone_card.notification_count(), 2);
    s.phone.card = Some(phone_card.into());
    let mut rt = rune::AppSpec::new(
        "Bar",
        (1400., 54.),
        || State::new(Prefs::default(), true),
        |s, cx| crate::ui::taskbar::strip(s, 1, 1400., cx.env().scale),
    )
    .with_state(s)
    .headless_runtime((1400., 54.), rune::Env::new(false, 1.));
    rt.frame(0.);
    assert!(rt.find("task-badge-com.squirrel.Discord.Discord").is_some());
    assert!(rt.find("notifications-badge").is_some());
    assert!(rt.find("phone-badge").is_some());
    let (clock_x, _) = rt.find("calendar").unwrap();
    let (phone_x, _) = rt.find("widget-Phone").unwrap();
    let (notif_x, _) = rt.find("notifications").unwrap();
    assert!(
        clock_x < phone_x && phone_x < notif_x,
        "Phone Link should sit between Clock ({clock_x}) and Notifications ({notif_x}), got {phone_x}"
    );
    rt.update(|s, _| s.shell.right.dnd = true);
    rt.frame(0.016);
    assert!(rt.find("notifications-badge").is_none());
}

#[test]
fn toggle_window_minimizes_focused_and_overflow_previous_foreground() {
    let mut s = State::new(Prefs::default(), true);
    let active = Window {
        hwnd: 42,
        pid: 100,
        monitor_id: 1,
        is_foreground: true,
        is_minimized: false,
        title: "Editor".into(),
        exe_path: r"C:\Apps\Editor.exe".into(),
        ..Default::default()
    };
    let minimized = Window {
        is_minimized: true,
        ..active.clone()
    };
    let background = Window {
        is_foreground: false,
        ..active.clone()
    };

    // Focused non-minimized window minimizes on click.
    s.toggle_window(&active);
    assert_eq!(s.shell.last_window_action, Some((42, 1)));

    // Minimized window restores/focuses on click.
    s.toggle_window(&minimized);
    assert_eq!(s.shell.last_window_action, Some((42, 0)));

    // Background window focuses on click.
    s.toggle_window(&background);
    assert_eq!(s.shell.last_window_action, Some((42, 0)));

    // Inside AppOverflow, the window that was foreground before opening overflow minimizes.
    let mut overflow = Popup::new(Surface::AppOverflow, 1, String::new());
    overflow.prev_foreground = Some(42);
    s.shell.popup = Some(overflow);
    s.toggle_window(&background);
    assert_eq!(s.shell.last_window_action, Some((42, 1)));

    // If Start is open, clicking the window icon focuses it rather than minimizing.
    s.shell.open = Some(1);
    s.toggle_window(&active);
    assert_eq!(s.shell.last_window_action, Some((42, 0)));
}

#[test]
fn non_pinnable_jumplist_height_matches_rendered_chrome_without_bottom_gap() {
    let mut s = State::new(Prefs::default(), true);
    s.shell.windows.push(Window {
        hwnd: 100,
        pid: 200,
        monitor_id: 1,
        title: "Steam".into(),
        aumid: Some("steamwebhelper".into()),
        ..Default::default()
    });
    let g = s
        .groups(1)
        .into_iter()
        .find(|g| g.key == "steamwebhelper")
        .expect("steamwebhelper group");
    assert!(!g.pinned && !pinnable_key(&g.key));

    let mut p = Popup::new(Surface::Menu, 1, "steamwebhelper".into());
    for i in 0..5 {
        p.jumps.push(Jump {
            category: "Recent".into(),
            title: format!("Game {i}"),
            file: format!("steam://run/{i}"),
            ..Default::default()
        });
    }
    for i in 0..5 {
        p.jumps.push(Jump {
            category: "Tasks".into(),
            title: format!("Task {i}"),
            file: format!("steam://open/{i}"),
            ..Default::default()
        });
    }

    let (w, h) = crate::ui::taskbar::popup_size(&s, &p, Some(&g), 1080.);
    assert_eq!(w, 248.);
    // Clamped jump list (312) + divider (9) + 3 running rows & padding (114) + no Pin row (0).
    assert_eq!(h, 435.);

    s.shell.popup = Some(p);
    let mut rt = rune::AppSpec::new(
        "JumpList",
        (w, h),
        || State::new(Prefs::default(), true),
        |s, cx| crate::ui::taskbar::popup(s, cx.window_size(), cx.env().scale),
    )
    .with_state(s)
    .headless_runtime((w, h), rune::Env::new(false, 1.));
    rt.frame(0.);

    // Bottom button ("Close window", height 33) must sit near the bottom edge (center y = h - 7 - 16.5 = 411.5),
    // not 34px higher due to subtracting a phantom "Pin to taskbar" row from the jump list height.
    assert!(rt.find("menu-Pin to taskbar").is_none());
    let (_, close_center_y) = rt.find("menu-Close window").expect("Close window button");
    let close_bottom = close_center_y + 16.5;
    assert!(
        (h - close_bottom - 7.).abs() <= 1.5,
        "expected ~7px bottom padding, got {} (h={h}, close_bottom={close_bottom})",
        h - close_bottom
    );

    // Also verify non-clamped jump list (2 categories, 4 items = 180px) has no bottom gap.
    rt.update(|s, _| {
        let p = s.shell.popup.as_mut().unwrap();
        p.jumps.clear();
        for i in 0..2 {
            p.jumps.push(Jump {
                category: "Recent".into(),
                title: format!("Game {i}"),
                file: format!("steam://run/{i}"),
                ..Default::default()
            });
        }
        for i in 0..2 {
            p.jumps.push(Jump {
                category: "Tasks".into(),
                title: format!("Task {i}"),
                file: format!("steam://open/{i}"),
                ..Default::default()
            });
        }
    });
    let short_h = {
        let p = rt.state.shell.popup.as_ref().unwrap();
        let (_, sh) = crate::ui::taskbar::popup_size(&rt.state, p, Some(&g), 1080.);
        sh
    };
    assert_eq!(short_h, 303.);
    rt.set_viewport((w, short_h), 1.);
    rt.frame(0.);
    let (_, short_close_y) = rt.find("menu-Close window").expect("Close window button");
    let short_bottom = short_close_y + 16.5;
    assert!(
        (short_h - short_bottom - 7.).abs() <= 1.5,
        "expected ~7px bottom padding for unclamped list, got {} (h={short_h}, close_bottom={short_bottom})",
        short_h - short_bottom
    );
}
