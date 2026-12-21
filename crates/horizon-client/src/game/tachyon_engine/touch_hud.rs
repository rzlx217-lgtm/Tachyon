//! Desktop tests of the touch HUD and engine snapshots, without Android or a GPU.
#[cfg(test)]
mod tests {
    use horizon_client::gamepad::{Button as PadButton, PadState};
    use horizon_client::hud::{HudAtlas, HudBatch, Rect};
    use horizon_client::tachyon_touch::hud::{self, Button, Control, Marker, State};
    use horizon_client::tachyon_touch::{
        Mode, TouchContext, TouchControls, TouchFeedback, TouchRequest,
    };
    use std::time::Duration;

    #[test]
    fn starling_shortcuts_fit_and_keep_custom_positions() {
        use horizon_client::touch::{Control as Key, TouchControls as Pad};
        for (w, h) in [(2400, 1080), (1280, 720), (1024, 768), (480, 854)] {
            for left in [false, true] {
                let mut pad = Pad::default();
                pad.viewport(w, h);
                pad.settings.left_handed = left;
                for scale in [0.75, 1.0, 1.5, 2.0] {
                    pad.settings.button_scale = scale;
                    let mut last: Option<f32> = None;
                    for key in [
                        Key::Debug,
                        Key::Chat,
                        Key::Pause,
                        Key::Settings,
                        Key::Perspective,
                    ] {
                        let p = pad.placement(key);
                        let [x, y, width, height] = p.rect(pad.aspect());
                        assert!(x >= 0. && y >= 0. && x + width <= 1. && y + height <= 1.);
                        assert_eq!(pad.control_at(p.center), Some(key));
                        if let Some(previous) = last {
                            assert!((p.center[0] - previous).abs() > width);
                        }
                        last = Some(p.center[0]);
                    }
                }
                pad.settings.layouts[0][Key::Chat as usize].center = [0.3, 0.2];
                assert_eq!(
                    pad.placement(Key::Chat).center,
                    [if left { 0.7 } else { 0.3 }, 0.2]
                );
            }
        }
    }

    #[test]
    fn thumb_targets_follow_the_gui_and_leave_all_nine_slots_free() {
        use horizon_client::touch::{Control as Key, Mode, TouchControls as Pad};
        for (w, h) in [(2400, 1080), (1280, 720), (1024, 768), (320, 240)] {
            for left in [false, true] {
                for (mode, split, _) in Mode::SCHEMES {
                    let mut pad = Pad::default();
                    pad.viewport(w, h);
                    pad.settings.mode = mode;
                    pad.settings.split_controls = split;
                    pad.settings.left_handed = left;
                    pad.settings.offhand_button = true;
                    pad.shield_available = true;
                    let saved = pad.settings.layouts;
                    for scale in [0.75, 1., 1.5, 2.] {
                        pad.settings.button_scale = scale;
                        for gui in [0, 1, 2] {
                            let [gw, gh] =
                                horizon_client::window::GuiSize::new([w, h], gui, false).size;
                            pad.set_hud_height(gh);
                            let stick = pad.placement(Key::Move);
                            assert_eq!(stick.center[0] > 0.5, left);
                            for i in -4..=4 {
                                let slot =
                                    [0.5 + (20 * i) as f32 / gw as f32, 1.0 - 10.0 / gh as f32];
                                assert_eq!(pad.control_at(slot), None, "{mode:?} slot {i}");
                            }
                            let mut seen: Vec<[f32; 4]> = Vec::new();
                            for key in Key::ALL {
                                if key == Key::Move || !pad.visible(key) {
                                    continue;
                                }
                                let p = pad.placement(key);
                                let [x, y, dx, dy] = p.rect(pad.aspect());
                                assert_eq!(
                                    pad.control_at(p.center),
                                    Some(key),
                                    "{w} {scale} {mode:?}"
                                );
                                assert!(x >= 0. && y >= 0. && x + dx <= 1.001 && y + dy <= 1.001);
                                for &[l, t, sw, sh] in &seen {
                                    assert!(
                                        x >= l + sw || l >= x + dx || y >= t + sh || t >= y + dy,
                                        "{key:?} {w} {scale} {mode:?} {x} {y} {l} {t}"
                                    );
                                }
                                seen.push([x, y, dx, dy]);
                                if matches!(key, Key::Inventory | Key::Offhand) {
                                    assert!(
                                        ((p.center[0] - 0.5).abs() - dx / 2.) * gw as f32 >= 121.
                                    );
                                }
                            }
                        }
                    }
                    assert_eq!(pad.settings.layouts, saved);
                    pad.settings.button_scale = 1.;
                    pad.settings.layouts[mode.index()][Key::Jump as usize].center = [0.36, 0.52];
                    near(
                        pad.placement(Key::Jump).center[0],
                        if left { 0.64 } else { 0.36 },
                    );
                }
            }
        }
    }

    #[test]
    fn mobile_engines_keep_the_same_targets_when_switching_profiles() {
        let mut starling = horizon_client::touch::TouchControls::default();
        let mut bedrock = TouchControls::default();
        for (w, h, gui_height) in [(2400, 1080, 270), (1280, 720, 240), (1024, 768, 256)] {
            starling.viewport(w, h);
            bedrock.viewport(w, h);
            starling.set_hud_height(gui_height);
            bedrock.set_hud_height(gui_height);
            for (mode, split, _) in Mode::SCHEMES {
                for left in [true, false] {
                    starling.settings.mode = mode;
                    bedrock.settings.mode = mode;
                    starling.settings.split_controls = split;
                    bedrock.settings.split_controls = split;
                    starling.settings.left_handed = left;
                    bedrock.settings.left_handed = left;
                    for button in bedrock.hud_buttons() {
                        let key = button.control;
                        let expected = starling.placement(key);
                        // The centre of the D-pad is its own crouch target.
                        let mut point = expected.center;
                        if mode == Mode::Dpad && key == Control::Move {
                            point[1] -= expected.size / 3.;
                        }
                        assert_eq!(bedrock.control_at(point), Some(key));
                        assert_eq!(bedrock.placement(key).size, expected.size);
                    }
                }
            }
        }
    }

    #[test]
    fn stretched_custom_buttons_fit_without_moving_the_saved_anchor() {
        let mut pad = horizon_client::touch::TouchControls::default();
        pad.viewport(480, 854);
        let mut key = horizon_client::touch::Placement::new(0.98, 0.01, 0.4);
        key.width_ratio = 3.;
        key.height_ratio = 1.5;
        let fitted = pad.fit_placement(key);
        let [x, y, w, h] = fitted.rect(pad.aspect());
        near(x, 0.);
        near(y, 0.);
        near(w, 1.);
        near(h, 240. / 854.);
        assert_eq!(key.center, [0.98, 0.01]);
    }

    #[test]
    fn starling_without_optional_textures_has_distinct_icons_and_feedback() {
        use horizon_client::touch::{
            Control as Key, TouchControls as Pad, draw_single_mcpe_control,
        };
        let pad = Pad::default();
        let mut atlas = HudAtlas::loading();
        atlas.sprites.clear();
        let mut icons = Vec::new();
        for key in Key::ALL {
            let mut b = batch([400, 300], 2.);
            let bounds = [12., 14., 64., 64.];
            draw_single_mcpe_control(&pad, &mut b, &atlas, key, bounds, 0xA6FFFFFF, false);
            assert!(!b.vertices.is_empty(), "{key:?}");
            let shape: Vec<_> = b.vertices.iter().map(|v| v.pos).collect();
            assert!(!icons.contains(&shape), "{key:?}");
            icons.push(shape);
            assert!(b.vertices.iter().all(|v| v.color >> 24 <= 166));
            if key != Key::Move {
                let normal: Vec<_> = b.vertices.iter().map(|v| v.color).collect();
                b.vertices.clear();
                draw_single_mcpe_control(&pad, &mut b, &atlas, key, bounds, 0xA6FFFFFF, true);
                assert_ne!(
                    normal,
                    b.vertices.iter().map(|v| v.color).collect::<Vec<_>>()
                );
            }
        }
    }

    fn button(control: Control) -> Button {
        Button {
            control,
            bounds: [40.25, 50.75, 90.0, 90.0],
            opacity: 0.65,
            pressed: false,
        }
    }
    fn batch(window: [u32; 2], scale: f32) -> HudBatch {
        let mut b = HudBatch::scratch(window);
        b.scale = scale;
        b.width = window[0] as f32 / scale;
        b.height = window[1] as f32 / scale;
        b
    }
    fn rect(u: f32, w: u32, h: u32) -> Rect {
        Rect {
            u0: u,
            v0: 0.1,
            u1: u + 0.02,
            v1: 0.12,
            w,
            h,
        }
    }
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.0001, "{a} != {b}");
    }
    fn stick(mode: Mode, left: [f32; 2]) -> State {
        State {
            mode,
            pad: PadState {
                left,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn paint(
        a: &HudAtlas,
        buttons: &[Button],
        state: &State,
        scale: f32,
        opacity: f32,
    ) -> HudBatch {
        let mut b = batch([400, 300], scale);
        hud::draw(&mut b, a, buttons, state, opacity);
        b
    }

    #[test]
    fn all_controls_have_an_offline_fallback_and_pressed_feedback() {
        let mut a = HudAtlas::loading();
        a.sprites.clear();
        for c in Control::ALL {
            let mut control = button(c);
            let normal = paint(&a, &[control], &State::default(), 2.0, 0.5);
            assert!(!normal.vertices.is_empty(), "{c:?}");
            assert!(
                normal
                    .vertices
                    .iter()
                    .all(|v| v.pos.iter().chain(&v.uv).all(|v| v.is_finite()))
            );
            assert!(normal.vertices.iter().all(|v| v.color >> 24 <= 83));
            control.pressed = true;
            let pressed = paint(&a, &[control], &State::default(), 2.0, 0.5);
            if c != Control::Move {
                let normal = normal.vertices.iter().map(|v| v.color).collect::<Vec<_>>();
                let pressed = pressed.vertices.iter().map(|v| v.color).collect::<Vec<_>>();
                assert_ne!(normal, pressed, "{c:?}");
            }
        }
        let b = paint(&a, &[button(Control::Jump)], &State::default(), 2.0, 0.0);
        assert!(b.vertices.is_empty());
        let state = stick(Mode::Dpad, [1.0, 1.0]);
        let b = paint(&a, &[button(Control::Move)], &state, 2.0, 1.0);
        assert!(!b.vertices.is_empty());
        assert!(
            b.vertices
                .iter()
                .all(|v| v.pos.iter().all(|v| v.is_finite()))
        );
    }

    #[test]
    fn hit_targets_and_drawing_share_physical_bounds_across_gui_scales() {
        let a = HudAtlas::loading();
        let control = button(Control::Offhand);
        let [x, y, w, h] = control.bounds;
        for window in [[401, 901], [1201, 480]] {
            for scale in [1.0, 2.0, 3.0, 4.0] {
                let mut b = batch(window, scale);
                hud::draw(&mut b, &a, &[control], &State::default(), 1.0);
                let first = &b.vertices[..6];
                near(first[0].pos[0] * scale, x);
                near(first[0].pos[1] * scale, y);
                near(first[2].pos[0] * scale, x + w);
                near(first[2].pos[1] * scale, y + h);
                assert_eq!(hud::control_at(&[control], [x, y]), Some(Control::Offhand));
                assert_eq!(
                    hud::control_at(&[control], [x + w, y + h]),
                    Some(Control::Offhand)
                );
                assert_eq!(hud::control_at(&[control], [x - 0.01, y]), None);
            }
        }
        assert_eq!(
            hud::control_at(&[control, button(Control::Use)], [x, y]),
            Some(Control::Use)
        );
        assert_eq!(hud::control_at(&[], [x, y]), None);
        for bounds in [
            [f32::NAN, y, w, h],
            [x, y, 0.0, h],
            [x, y, w, -1.0],
            [f32::MAX, y, f32::MAX, h],
        ] {
            let invalid = Button { bounds, ..control };
            let b = paint(&a, &[invalid], &State::default(), 1.0, 1.0);
            assert!(b.vertices.is_empty());
            assert_eq!(hud::control_at(&[invalid], [x, y]), None);
        }
    }

    #[test]
    fn joystick_displacement_and_fitted_glyphs_follow_the_fork() {
        let mut a = HudAtlas::loading();
        a.sprites
            .insert("gui/bedrock/ui/joystick_frame".into(), rect(0.2, 32, 32));
        a.sprites
            .insert("gui/bedrock/ui/joystick_knob".into(), rect(0.3, 16, 16));
        let control = button(Control::Move);
        let state = stick(Mode::Crosshair, [0.6, 0.8]);
        let mut b = paint(&a, &[control], &state, 2.0, 1.0);
        assert_eq!(b.vertices.len(), 12);
        near(b.vertices[0].uv[0], 0.2 + 0.5 / a.width as f32);
        near(
            b.vertices[6].pos[0] * b.scale,
            control.bounds[0] + 90.0 * (0.33 + 0.6 * 0.25),
        );
        near(
            b.vertices[6].pos[1] * b.scale,
            control.bounds[1] + 90.0 * (0.33 - 0.8 * 0.25),
        );
        near(
            (b.vertices[7].pos[0] - b.vertices[6].pos[0]) * b.scale,
            90.0 * 0.34,
        );
        a.sprites
            .insert("gui/bedrock/ui/more-dots".into(), rect(0.4, 20, 5));
        b.vertices.clear();
        let inventory = button(Control::Inventory);
        hud::draw(&mut b, &a, &[inventory], &State::default(), 1.0);
        let glyph = &b.vertices[b.vertices.len() - 6..];
        near((glyph[1].pos[0] - glyph[0].pos[0]) * b.scale, 90.0 * 0.6);
        near(
            (glyph[2].pos[1] - glyph[1].pos[1]) * b.scale,
            90.0 * 0.6 / 4.0,
        );
        assert!(inventory.contains([inventory.bounds[0], inventory.bounds[1]]));
    }

    #[test]
    fn contextual_icons_keep_swim_fly_mount_and_dpad_priority() {
        let mut a = HudAtlas::loading();
        let cases = [
            (
                Control::Jump,
                [true, true, true, true],
                "controls/waterascend",
            ),
            (
                Control::Sneak,
                [true, true, true, true],
                "controls/waterdescend",
            ),
            (
                Control::Jump,
                [true, false, true, true],
                "controls/flyingascend",
            ),
            (
                Control::Sneak,
                [true, false, true, true],
                "controls/flyingdescend",
            ),
            (
                Control::Sneak,
                [true, false, false, true],
                "controls/dismount",
            ),
            (
                Control::Jump,
                [true, false, false, false],
                "controls/jump_dpad",
            ),
            (
                Control::Sneak,
                [true, false, false, false],
                "controls/sneak_dpad",
            ),
            (Control::Jump, [false; 4], "ui/jump"),
            (Control::Sneak, [false; 4], "ui/sneak"),
        ];
        for (i, (_, _, name)) in cases.iter().enumerate() {
            a.sprites.insert(
                format!("gui/bedrock/{name}"),
                rect(0.2 + i as f32 * 0.02, 16, 16),
            );
            a.sprites.insert(
                format!("gui/bedrock/{name}_pressed"),
                rect(0.5 + i as f32 * 0.02, 16, 16),
            );
        }
        for (i, (c, context, _)) in cases.into_iter().enumerate() {
            let [dpad, swimming, vertical_movement, mounted] = context;
            let state = State {
                mode: if dpad { Mode::Dpad } else { Mode::Crosshair },
                context: TouchContext {
                    swimming,
                    vertical_movement,
                    mounted,
                    sneaking: c == Control::Sneak,
                    ..Default::default()
                },
                ..Default::default()
            };
            let control = Button {
                pressed: c == Control::Jump,
                ..button(c)
            };
            let b = paint(&a, &[control], &state, 1.0, 1.0);
            assert_eq!(b.vertices.len(), 6);
            near(
                b.vertices[0].uv[0],
                0.5 + i as f32 * 0.02 + 0.5 / a.width as f32,
            );
        }
        a.sprites.remove("gui/bedrock/ui/jump_pressed");
        let control = Button {
            pressed: true,
            ..button(Control::Jump)
        };
        let b = paint(&a, &[control], &State::default(), 1.0, 1.0);
        assert_eq!(b.vertices.len(), 6);
        assert_eq!(b.vertices[0].color.to_le_bytes(), [160, 160, 160, 166]);
    }

    #[test]
    fn dpad_draws_diagonals_only_along_the_active_vertical_row() {
        let mut a = HudAtlas::loading();
        let names = [
            "up",
            "left",
            "right",
            "down",
            "up_left",
            "up_right",
            "down_left",
            "down_right",
        ];
        for (i, name) in names.iter().enumerate() {
            a.sprites.insert(
                format!("gui/bedrock/controls/{name}"),
                rect(0.2 + i as f32 * 0.02, 16, 16),
            );
            a.sprites.insert(
                format!("gui/bedrock/controls/{name}_pressed"),
                rect(0.5 + i as f32 * 0.02, 16, 16),
            );
        }
        for (left, count, diagonal, pressed) in [
            ([0.0, 0.0], 24, 0.0, 0.0),
            ([1.0, 1.0], 36, 0.28, 0.6),
            ([-1.0, -1.0], 36, 0.62, 0.34),
        ] {
            let state = stick(Mode::Dpad, left);
            let b = paint(&a, &[button(Control::Move)], &state, 1.0, 1.0);
            assert_eq!(b.vertices.len(), count);
            if count == 36 {
                near(b.vertices[24].uv[0], diagonal + 0.5 / a.width as f32);
                near(b.vertices[30].uv[0], pressed + 0.5 / a.width as f32);
            }
        }
    }

    #[test]
    fn mining_fill_is_a_complete_growing_circle_with_a_stationary_rim() {
        let a = HudAtlas::loading();
        let mut rim = Vec::new();
        for (progress, radius) in [
            (0.0, 0.0),
            (0.25, 3.625),
            (0.5, 7.25),
            (1.0, 14.5),
            (2.0, 14.5),
            (f32::NAN, 0.0),
            (-1.0, 0.0),
        ] {
            let state = State {
                marker: Some(Marker {
                    point: [120.0, 100.0],
                    size: 32.0,
                    progress,
                }),
                ..Default::default()
            };
            let b = paint(&a, &[], &state, 2.0, 1.0);
            assert_eq!(b.vertices.len(), if radius == 0.0 { 768 } else { 1536 });
            let positions = b.vertices[..768].iter().map(|v| v.pos).collect::<Vec<_>>();
            if rim.is_empty() {
                rim = positions;
            } else {
                assert_eq!(positions, rim);
            }
            if radius > 0.0 {
                for segment in b.vertices[768..1152].chunks_exact(6) {
                    near(
                        (segment[0].pos[0] - 60.0).hypot(segment[0].pos[1] - 50.0),
                        radius,
                    );
                    assert_eq!(segment[2].pos, [60.0, 50.0]);
                }
                near(b.vertices[768].pos[0], 60.0 + radius);
                near(b.vertices[768 + 32 * 6].pos[0], 60.0 - radius);
            }
        }
        let state = State {
            marker: Some(Marker {
                point: [f32::NAN, 0.0],
                size: 32.0,
                progress: 1.0,
            }),
            ..Default::default()
        };
        let b = paint(&a, &[], &state, 1.0, 1.0);
        assert!(b.vertices.is_empty());
    }

    #[test]
    fn engine_snapshots_use_existing_layout_visibility_and_hit_geometry() {
        let mut t = TouchControls::default();
        assert!(t.hud_buttons().is_empty());
        for (mode, split, _) in Mode::SCHEMES {
            t.settings.mode = mode;
            t.settings.split_controls = split;
            t.settings.offhand_button = true;
            t.settings.shield_button = true;
            t.settings.button_visibility[Control::Chat as usize] = 2;
            for window in [[401, 901], [1201, 480]] {
                t.viewport(window[0], window[1]);
                let [w, h] = window.map(|v| v as f32);
                for mirrored in [false, true] {
                    t.settings.left_handed = mirrored;
                    t.settings.swap_jump_sneak = mirrored;
                    t.settings.button_scale = if mirrored { 1.5 } else { 1.0 };
                    let before = t.settings.clone();
                    let buttons = t.hud_buttons();
                    let expected = Control::ALL
                        .into_iter()
                        .filter(|c| t.visible(*c))
                        .collect::<Vec<_>>();
                    assert_eq!(
                        buttons.iter().map(|b| b.control).collect::<Vec<_>>(),
                        expected
                    );
                    assert!(
                        !buttons
                            .iter()
                            .any(|b| matches!(b.control, Control::Chat | Control::Shield))
                    );
                    for b in &buttons {
                        let p = t.placement(b.control);
                        let r = p.rect(w / h);
                        for (actual, expected) in [
                            (b.bounds[0], r[0] * w),
                            (b.bounds[1], r[1] * h),
                            (b.bounds[0] + b.bounds[2], (r[0] + r[2]) * w),
                            (b.bounds[1] + b.bounds[3], (r[1] + r[3]) * h),
                        ] {
                            near(actual, expected);
                        }
                        assert_eq!(
                            hud::control_at(&buttons, [p.center[0] * w, p.center[1] * h]),
                            t.control_at(p.center),
                            "{mode:?}, {window:?}, mirrored={mirrored}, control={:?}",
                            b.control
                        );
                    }
                    let offhand = *buttons
                        .iter()
                        .find(|b| b.control == Control::Offhand)
                        .unwrap();
                    let a = HudAtlas::loading();
                    for scale in [1.0, 2.0, 3.0, 4.0] {
                        let mut b = HudBatch::scratch(window);
                        b.scale = scale;
                        hud::draw(&mut b, &a, &[offhand], &State::default(), 1.0);
                        near(b.vertices[0].pos[0] * scale / w, offhand.bounds[0] / w);
                        near(b.vertices[0].pos[1] * scale / h, offhand.bounds[1] / h);
                        near(
                            b.vertices[2].pos[0] * scale / w,
                            (offhand.bounds[0] + offhand.bounds[2]) / w,
                        );
                        near(
                            b.vertices[2].pos[1] * scale / h,
                            (offhand.bounds[1] + offhand.bounds[3]) / h,
                        );
                    }
                    assert_eq!(t.settings, before);
                }
            }
        }
    }

    #[test]
    fn engine_snapshots_preserve_inclusive_edges_and_overlap_priority() {
        let mut t = TouchControls::default();
        t.viewport(401, 901);
        t.settings.left_handed = true;
        t.settings.button_scale = 1.5;
        let attack = t.placement(Control::Attack).center;
        let use_rect = t.placement(Control::Use).rect(401.0 / 901.0);
        // In this fitted portrait layout, Attack's center is on Use's bottom edge.
        assert_eq!(attack[1], use_rect[1] + use_rect[3]);
        assert_eq!(t.control_at(attack), Some(Control::Use));
        let buttons = t.hud_buttons();
        let use_button = buttons.iter().find(|b| b.control == Control::Use).unwrap();
        let edge = [attack[0] * 401.0, attack[1] * 901.0];
        assert_eq!(hud::control_at(&buttons, edge), Some(Control::Use));
        let [x, y, w, h] = use_button.bounds;
        assert_eq!(y + h, edge[1]);
        let [nx, ny, nw, nh] = use_rect;
        for point in [[nx, ny], [nx + nw, ny], [nx, ny + nh], [nx + nw, ny + nh]] {
            let physical = [point[0] * 401.0, point[1] * 901.0];
            assert!(use_button.contains(physical));
            assert_eq!(hud::control_at(&buttons, physical), t.control_at(point));
        }
        // Inclusion stays exact: no epsilon may enlarge the physical hit target.
        for point in [
            [x.next_down(), y + h / 2.0],
            [(x + w).next_up(), y + h / 2.0],
            [x + w / 2.0, y.next_down()],
            [x + w / 2.0, (y + h).next_up()],
        ] {
            assert!(!use_button.contains(point));
        }
        assert_eq!(
            hud::control_at(&buttons, [edge[0], edge[1].next_up()]),
            Some(Control::Attack)
        );
        assert_eq!(
            t.control_at([attack[0], attack[1].next_up()]),
            Some(Control::Attack)
        );
    }

    #[test]
    fn snapshots_keep_held_feedback_and_do_not_consume_input() {
        let mut t = TouchControls::default();
        t.viewport(1600, 900);
        t.settings.mode = Mode::Tap;
        t.context.swimming = true;
        t.context.held_item = Some("minecraft:bow".into());
        let jump = t.placement(Control::Jump).center;
        assert!(t.down(1, jump, Duration::ZERO));
        t.moved(1, [0.55, 0.4]);
        let chat = t.placement(Control::Chat).center;
        assert!(t.down(2, chat, Duration::ZERO));
        let buttons = t.hud_buttons();
        for control in [Control::Jump, Control::Chat] {
            assert!(
                buttons
                    .iter()
                    .find(|b| b.control == control)
                    .unwrap()
                    .pressed
            );
        }
        let feedback = TouchFeedback {
            break_progress: 0.5,
            ..Default::default()
        };
        let state = t.hud_state(Some([0.2, 0.3]), feedback);
        let marker = state.marker.unwrap();
        near(marker.point[0], 320.0);
        near(marker.point[1], 270.0);
        assert_eq!(marker.size, t.settings.circle_size);
        assert_eq!(marker.progress, feedback.break_progress);
        t.context.held_item = None;
        assert_eq!(state.context.held_item.as_deref(), Some("minecraft:bow"));
        assert!(state.context.swimming && state.pad.held(PadButton::South));
        let a = HudAtlas::loading();
        let mut b = batch([1600, 900], 3.0);
        t.draw(&mut b, &a, Some([0.2, 0.3]), feedback, 1.0);
        assert!(!b.vertices.is_empty());
        let frame = t.poll_frame();
        assert_eq!(frame.edges, [(PadButton::South, true)]);
        assert_eq!(frame.requests, [TouchRequest::Chat]);
        t.clear();
        assert!(t.hud_buttons().iter().all(|b| !b.pressed));
        t.settings.mode = Mode::Crosshair;
        assert!(t.hud_state(Some([0.2, 0.3]), feedback).marker.is_none());
        t.settings.mode = Mode::Dpad;
        t.settings.split_controls = true;
        assert!(t.hud_state(Some([0.2, 0.3]), feedback).marker.is_none());
        t.settings.split_controls = false;
        t.context.force_crosshair = true;
        assert!(t.hud_state(Some([0.2, 0.3]), feedback).marker.is_none());
        t.context.force_crosshair = false;
        assert!(t.hud_state(None, feedback).marker.is_none());
    }
}
