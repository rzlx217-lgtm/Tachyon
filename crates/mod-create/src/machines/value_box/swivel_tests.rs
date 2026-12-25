use super::*;
use crate::compat::{
    ClientTickPostEvent, EquipmentSlot, HudBatch, ModBlockEntity, NativeClientState, NativeHit,
    NativeScreenKind, NativeScreenView, ScreenClosingEvent, ScreenMouseButtonPressedPreEvent,
    ScreenRenderPostEvent,
};
use crate::machines::value_box_draw::{looked_at, shown};
use crate::machines::value_box_screen;
use std::cell::RefCell;

#[derive(Default)]
struct Base {
    mode: Option<String>,
    wrench: bool,
    sounds: usize,
    screen: Option<String>,
    labels: RefCell<BTreeMap<String, [f32; 2]>>,
    sent: Vec<Message>,
}

impl Host for Base {
    fn window(&self) -> bool {
        true
    }
    fn sneaking(&self) -> bool {
        false
    }
    fn translate(&self, key: &str) -> Option<String> {
        Some(
            match key {
                "tachyon_aeronautics.swivel.locked_default" => "Buka dengan redstone",
                "tachyon_aeronautics.swivel.unlocked_default" => "Kunci dengan redstone",
                _ => key,
            }
            .into(),
        )
    }
    fn mod_screen_open(&mut self, id: &str) -> bool {
        self.screen = Some(id.into());
        true
    }
    fn mod_screen(&self) -> Option<&str> {
        self.screen.as_deref()
    }
    fn mod_screen_close(&mut self, _: &str) {
        self.screen = None;
    }
    fn text_width(&self, text: &str) -> f32 {
        text.len() as f32 * 6.
    }
    fn text(&self, _: &mut HudBatch, text: &str, at: [f32; 2], _: u32, _: bool) {
        self.labels.borrow_mut().insert(
            text.into(),
            [at[0] + self.text_width(text) / 2., at[1] + 4.],
        );
    }
    fn fill(&self, _: &mut HudBatch, _: [f32; 4], _: u32) {}
    fn sprite(&self, _: &mut HudBatch, _: &str, _: [f32; 4], _: [f32; 4]) -> bool {
        false
    }
    fn net_send_to_server(&mut self, channel: &str, data: &[u8]) -> Result<(), String> {
        assert_eq!(channel, input::CHANNEL);
        self.sent.push(Message::decode(data).unwrap());
        Ok(())
    }
    fn block(&self, _: Pos) -> String {
        swivel::BLOCK.into()
    }
    fn mod_block_entity(&self, _: Pos) -> Option<ModBlockEntity> {
        None
    }
    fn block_property(&self, _: Pos, key: &str) -> Option<String> {
        match key {
            "facing" => Some("up".into()),
            "locking" => self.mode.clone(),
            _ => None,
        }
    }
    fn set_block_property(&mut self, _: Pos, key: &str, value: &str) -> bool {
        assert_eq!(key, "locking");
        self.mode = Some(value.into());
        true
    }
    fn play_sound(&mut self, _: &str, _: Vec3, _: usize, _: f32, _: f32) -> bool {
        self.sounds += 1;
        true
    }
    fn equipment(&self, _: EquipmentSlot) -> Option<ItemStack> {
        self.wrench.then(|| ItemStack::new("create:wrench", 1))
    }
    fn client_state(&self) -> Option<NativeClientState> {
        Some(NativeClientState {
            eye_position: Some([0.5, 0.1875, -2.0]),
            screen: NativeScreenKind::Playing,
            ..Default::default()
        })
    }
    fn raycast(&self, _: f32) -> Option<NativeHit> {
        Some(NativeHit {
            block_x: 0,
            block_y: 0,
            block_z: 0,
            x: 0.5,
            y: 0.1875,
            z: 0.0,
            block: swivel::BLOCK.into(),
        })
    }
    fn block_collision(&self, _: Pos) -> Vec<[f64; 6]> {
        vec![[0., 0., 0., 1., 1., 1.]]
    }
}

#[test]
fn swivel_panel_reads_the_base_and_accepts_only_valid_lateral_edits() {
    let mut base = Base::default();
    let looked = looked_at(&base).unwrap();
    let initial = shown(&base, &looked);
    assert_eq!(initial.len(), 4);
    assert_eq!(initial.iter().filter(|item| item.hovered).count(), 1);
    assert!(initial[0].hovered);
    assert_eq!(initial[0].values.scroll, 1);
    let id = initial[0].def.net_id;
    let player = NativeServerPlayer {
        uuid: 1,
        name: String::new(),
        permission: 0,
        dimension: "minecraft:overworld".into(),
        position: [0., 0., -2.],
        game_mode: 0,
        health: 20.,
        yaw: 0.,
        pitch: 0.,
        entity_id: 1,
        address: String::new(),
        latency: 0,
        protocol: 0,
        xp_level: 0,
        xp_progress: 0.,
        on_ground: true,
        flying: false,
        may_fly: false,
        invulnerable: false,
        walk_speed: 0.1,
        fly_speed: 0.05,
        sneaking: false,
        eye_height: 1.62,
        selected_slot: 0,
        nickname: None,
        hidden: None,
        fake: false,
        using_item: false,
        blocking: false,
        sprinting: false,
        gliding: false,
    };
    let set = |base: &mut Base, net_id, face, row, value| {
        let side = Dir::ALL.iter().position(|&d| d == face).unwrap() as u8;
        let msg = Message::Set {
            pos: [0; 3],
            net_id,
            side,
            row,
            value,
        };
        handle(base, &player, Message::decode(&msg.encode()).unwrap());
    };
    for (value, name) in [
        (0, "always_locked"),
        (1, "locked_default"),
        (2, "unlocked_default"),
        (3, "always_unlocked"),
    ] {
        set(&mut base, id, Dir::North, 0, value);
        assert_eq!(base.mode.as_deref(), Some(name));
        assert_eq!(shown(&base, &looked)[0].values.scroll, value);
    }
    let feedback = base.sounds;
    assert!(feedback > 0);
    for (net, side, row, value) in [
        (id, Dir::North, 0, 3),
        (id, Dir::North, 0, -1),
        (id, Dir::North, 0, 4),
        (id, Dir::North, 1, 0),
        (id, Dir::Up, 0, 0),
        (0, Dir::North, 0, 0),
    ] {
        set(&mut base, net, side, row, value);
        assert_eq!(base.mode.as_deref(), Some("always_unlocked"));
        assert_eq!(base.sounds, feedback);
    }
    base.wrench = true;
    assert!(looked_at(&base).is_none());
}

#[test]
fn first_tap_to_close_decides_whether_the_swivel_edit_is_sent() {
    let mut base = Base::default();
    let board = value_box_screen::hooks();
    let mut batch = HudBatch::default();
    batch.width = 320.;
    batch.height = 180.;
    let mut screen = NativeScreenView {
        id: "mod",
        menu: None,
        title: None,
        rect: [0., 0., 320., 180.],
        slots: 0,
        mouse: [0.; 2],
        partial_tick: 0.,
    };
    for first in ["X", "OK"] {
        assert!(value_box_screen::kinetic_use(&base, true));
        board.client_tick_post(&mut base, &mut ClientTickPostEvent {});
        for (label, taps) in [
            ("Buka dengan redstone", &[">"][..]),
            ("Kunci dengan redstone", &[first, "OK"][..]),
        ] {
            base.labels.borrow_mut().clear();
            board.screen_render_post(
                &base,
                &mut ScreenRenderPostEvent {
                    batch: &mut batch,
                    screen: &screen,
                },
            );
            let labels = base.labels.borrow();
            assert!(labels.contains_key(label), "{labels:?}");
            for button in taps {
                screen.mouse = labels[*button];
                board.screen_mouse_button_pressed_pre(
                    &base,
                    &mut ScreenMouseButtonPressedPreEvent {
                        screen: &screen,
                        button: 0,
                        modifiers: 0,
                    },
                );
            }
        }
        board.client_tick_post(&mut base, &mut ClientTickPostEvent {});
        assert!(base.screen.is_none());
        board.screen_closing(&base, &mut ScreenClosingEvent { screen: &screen });
        if first == "X" {
            assert!(base.sent.is_empty());
        } else {
            assert!(matches!(
                &base.sent[..],
                [Message::Set {
                    value: 2,
                    row: 0,
                    ..
                }]
            ));
        }
    }
}
