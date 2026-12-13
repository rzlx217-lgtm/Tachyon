//! One line shared by every nameplate on the vessel.

use super::{BRASS, LEFT_MOUSE, PANEL_BG, TEXT_LIGHT, TEXT_MUTED, draw_box, in_rect};
use crate::net::{ClientMsg, NAME_LIMIT, name_character, valid_name};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets, utf16_len};
use mod_api::{ClientHost, DrawContext, Text};

#[derive(Debug)]
pub(super) struct NameplateScreen {
    vessel_id: u64,
    block_index: u32,
    original: String,
    pub(super) widgets: Widgets,
    field: WidgetId,
    apply: WidgetId,
    cancel: WidgetId,
}

#[derive(Debug, PartialEq)]
pub(super) enum EditAction {
    Editing,
    Apply(ClientMsg),
    Cancel,
}

impl NameplateScreen {
    pub(super) fn new(host: &dyn ClientHost, vessel_id: u64, block_index: u32, name: &str) -> Self {
        let mut widgets = Widgets::new();
        let mut input = TextField::new([0.0; 4], NAME_LIMIT);
        input.set_value(name);
        let field = widgets.add_text_field(input);
        widgets.set_focus(host, Some(field));
        let button = |key| Button::new([0.0; 4], Text::translate(key, vec![]));
        let apply = widgets.add_button(button("tachyon_aeronautics.nameplate.apply"));
        let cancel = widgets.add_button(button("tachyon_aeronautics.nameplate.cancel"));
        Self {
            vessel_id,
            block_index,
            original: name.to_owned(),
            widgets,
            field,
            apply,
            cancel,
        }
    }

    pub(super) fn typing(&self) -> bool {
        self.widgets.focused() == Some(self.field)
    }

    fn layout(&mut self, [width, height]: [f32; 2]) -> [f32; 4] {
        let w = (width - 12.0).clamp(120.0, 244.0);
        let x = ((width - w) / 2.0).floor();
        let y = ((height - 88.0) / 2.0).floor();
        let half = (w - 26.0) / 2.0;
        self.widgets.text_field_mut(self.field).unwrap().rect =
            [x + 10.0, y + 25.0, w - 20.0, 22.0];
        self.widgets.button_mut(self.apply).unwrap().rect = [x + 10.0, y + 55.0, half, 23.0];
        self.widgets.button_mut(self.cancel).unwrap().rect =
            [x + w / 2.0 + 3.0, y + 55.0, half, 23.0];
        [x, y, w, 88.0]
    }

    pub(super) fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
    ) {
        let panel = self.layout(draw.size());
        let [x, y, w, _] = panel;
        draw_box(draw, panel, PANEL_BG, BRASS);
        let title = "tachyon_aeronautics.nameplate.title";
        let field = self.widgets.text_field_mut(self.field).unwrap();
        field.message = host.translate(title).unwrap_or_else(|| title.into());
        draw.text(&field.message, [x + 10.0, y + 10.0], TEXT_LIGHT, true);
        let count = format!("{}/{NAME_LIMIT}", utf16_len(field.value()));
        let right = x + w - 10.0 - draw.text_width(&count);
        draw.text(&count, [right, y + 10.0], TEXT_MUTED, false);
        let _ = self.widgets.draw(draw, host, mouse);
    }

    pub(super) fn type_char(&mut self, host: &dyn ClientHost, c: char) {
        if name_character(c) {
            self.widgets.char_typed(host, c);
        }
    }

    pub(super) fn key(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) -> EditAction {
        let key = match key {
            "key.keyboard.escape" => return EditAction::Cancel,
            "key.keyboard.kp.enter" => "key.keyboard.enter",
            key => key,
        };
        let outcome = self.widgets.key_pressed(host, key, modifiers);
        // A clipboard paste may contain Unicode line separators the chat filter allows.
        if matches!(outcome, Outcome::Changed(_)) {
            let field = self.widgets.text_field_mut(self.field).unwrap();
            if !valid_name(field.value()) {
                let clean: String = field
                    .value()
                    .chars()
                    .filter(|&c| name_character(c))
                    .collect();
                field.set_value(&clean);
            }
        }
        self.action(outcome)
    }

    pub(super) fn click(
        &mut self,
        host: &dyn ClientHost,
        screen: [f32; 2],
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
    ) -> EditAction {
        if button == LEFT_MOUSE && !in_rect(mouse, self.layout(screen)) {
            return EditAction::Cancel;
        }
        let outcome = self.widgets.mouse_pressed(host, mouse, button, modifiers);
        self.action(outcome)
    }

    fn action(&self, outcome: Outcome) -> EditAction {
        match outcome {
            Outcome::Pressed(id) if id == self.cancel => EditAction::Cancel,
            Outcome::Pressed(id) | Outcome::Submitted(id)
                if id == self.apply || id == self.field =>
            {
                let name = self.widgets.text_field(self.field).unwrap().value();
                // Opening and accepting an untouched field shouldn't undo another player's edit.
                if name == self.original {
                    return EditAction::Cancel;
                }
                EditAction::Apply(ClientMsg::SetNameplate {
                    vessel_id: self.vessel_id,
                    block_index: self.block_index,
                    name: name.to_owned(),
                })
            }
            _ => EditAction::Editing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::*;

    #[derive(Default)]
    struct Keyboard {
        open: bool,
        sent: Vec<ClientMsg>,
    }
    impl mod_api::Host for Keyboard {}
    mod_api::impl_host_areas!(Keyboard);
    impl ClientHost for Keyboard {}
    mod_api::impl_client_host_areas!(Keyboard, except(client_input, effects, screens, payloads));
    impl ScreensClientHost for Keyboard {
        fn mod_screen(&self) -> Option<&str> {
            self.open.then_some(crate::ID)
        }

        fn mod_screen_open(&mut self, id: &str) -> bool {
            self.open = id == crate::ID;
            self.open
        }

        fn mod_screen_close(&mut self, id: &str) {
            if id == crate::ID {
                self.open = false;
            }
        }
    }
    impl PayloadsClientHost for Keyboard {
        fn send_payload_to_server(
            &mut self,
            id: &mod_api::PayloadId,
            bytes: mod_api::PayloadBytes,
        ) -> Result<mod_api::PayloadAccepted, mod_api::PayloadSendError> {
            assert_eq!(id.0, crate::net::PAYLOAD_ID);
            self.sent.push(ClientMsg::decode(&bytes.0).unwrap());
            Ok(mod_api::PayloadAccepted::Queued)
        }
    }
    impl ClientInputClientHost for Keyboard {
        fn millis(&self) -> u64 {
            1
        }

        fn clipboard_text(&self) -> Option<String> {
            Some("青\n空\u{2028}🛩".into())
        }
    }
    impl EffectsClientHost for Keyboard {
        fn play_local_sound(&self, _: &mod_api::SoundPlay, _: u32) -> Option<mod_api::SoundRef> {
            None
        }
    }

    fn apply(name: &str) -> EditAction {
        EditAction::Apply(ClientMsg::SetNameplate {
            vessel_id: 18,
            block_index: 6,
            name: name.into(),
        })
    }

    #[test]
    fn editing_keeps_a_single_line_and_submits_only_changes() {
        let host = Keyboard::default();
        let mut screen = NameplateScreen::new(&host, 18, 6, "Aero");
        assert!(screen.typing());
        assert_eq!(
            screen.key(&host, "key.keyboard.enter", 0),
            EditAction::Cancel
        );
        screen.key(&host, "key.keyboard.left", 0);
        screen.key(&host, "key.keyboard.backspace", 0);
        screen.type_char(&host, 'e');
        screen.type_char(&host, '\n');
        assert_eq!(screen.key(&host, "key.keyboard.enter", 0), apply("Aeeo"));
        screen.key(&host, "key.keyboard.a", 2);
        screen.key(&host, "key.keyboard.v", 2);
        assert_eq!(screen.key(&host, "key.keyboard.enter", 0), apply("青空🛩"));
        screen.key(&host, "key.keyboard.a", 2);
        screen.key(&host, "key.keyboard.delete", 0);
        assert_eq!(screen.key(&host, "key.keyboard.enter", 0), apply(""));
        for _ in 0..20 {
            screen.type_char(&host, '🛩');
        }
        assert_eq!(
            screen.key(&host, "key.keyboard.keypad.enter", 0),
            apply(&"🛩".repeat(16))
        );
    }

    #[test]
    fn tap_apply_or_cancel_and_escape() {
        let host = Keyboard::default();
        let mut screen = NameplateScreen::new(&host, 18, 6, "A");
        screen.type_char(&host, 'B');
        let tap =
            |screen: &mut NameplateScreen, x| screen.click(&host, [320., 180.], [x, 112.], 0, 0);
        assert_eq!(tap(&mut screen, 95.), apply("AB"));
        assert_eq!(tap(&mut screen, 225.), EditAction::Cancel);
        assert_eq!(tap(&mut screen, 10.), EditAction::Cancel);
        assert_eq!(
            screen.key(&host, "key.keyboard.escape", 0),
            EditAction::Cancel
        );
    }

    #[test]
    fn controller_click_submits_once_and_releases_keyboard_focus() {
        use super::super::{
            ActiveUi, clear, lock, nameplate_pad_click, nameplate_typing, queue_nameplate, tick,
        };

        clear();
        let mut host = Keyboard::default();
        queue_nameplate(&host, 18, 6, "A");
        tick(&mut host);
        assert!(host.open);
        {
            let mut ui = lock();
            ui.last_screen = [320., 180.];
            let Some(ActiveUi::Nameplate(plate)) = ui.active.as_mut() else {
                panic!("missing nameplate editor");
            };
            plate.type_char(&host, 'B');
        }
        assert!(nameplate_typing());
        assert!(nameplate_pad_click(&host, [95., 112.]));
        assert!(!nameplate_typing());
        assert!(!nameplate_pad_click(&host, [95., 112.]));
        tick(&mut host);
        assert!(!host.open);
        assert_eq!(
            host.sent,
            [ClientMsg::SetNameplate {
                vessel_id: 18,
                block_index: 6,
                name: "AB".into(),
            }]
        );
        clear();
    }
}
