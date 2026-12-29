//! Linked Typewriter screen: a playable keyboard whose keys carry Redstone
//! Link frequency pairs. Holding a physical key (or a pointer on a cell, for
//! touch) transmits while held; frequency slots copy the item held when the
//! screen opened.

use std::collections::BTreeSet;

use mod_api::{ClientHost, DrawContext};

use super::{
    BRASS, BTN_CLOSE, BTN_NEUTRAL, PANEL_BG, SLOT_BG, TEXT_LIGHT, TEXT_MUTED, draw_box,
    draw_button, in_rect,
};
use crate::net::{ClientMsg, TYPEWRITER_KEYS, valid_typewriter_frequency};

const BAR_FILL: u32 = 0xFF_D79B3A;
/// First key index of each keyboard row (digits, Q, A, Z, space).
const ROW_STARTS: [usize; 5] = [0, 10, 20, 29, 36];
const ROW_INDENT: [f32; 5] = [0.0, 0.0, 0.5, 1.5, 2.5];

#[derive(Clone, Debug)]
pub(super) struct LinkedTypewriter {
    vessel_id: u64,
    block_index: u32,
    held_item: String,
    frequencies: Vec<[String; 2]>,
    selected: usize,
    physical: BTreeSet<u8>,
    pointer: Option<u8>,
    sent: BTreeSet<u8>,
}

pub(super) struct ClickOutcome {
    pub msgs: Vec<ClientMsg>,
    pub close: bool,
}

#[derive(Clone, Copy)]
struct Layout {
    panel: [f32; 4],
    close: [f32; 4],
    cell_w: f32,
    cell_h: f32,
    origin: [f32; 2],
    slot1: [f32; 4],
    slot2: [f32; 4],
    clear: [f32; 4],
}

impl Layout {
    fn new(screen: [f32; 2]) -> Self {
        let w = (screen[0] - 16.0).clamp(252.0, 480.0);
        let h = 258.0;
        let x = ((screen[0] - w) * 0.5).floor();
        let y = ((screen[1] - h) * 0.5).floor().max(4.0);
        let cell_w = (w - 24.0) / 10.0;
        Self {
            panel: [x, y, w, h],
            close: [x + w - 28.0, y + 5.0, 22.0, 20.0],
            cell_w,
            cell_h: 24.0,
            origin: [x + 12.0, y + 30.0],
            slot1: [x + 12.0, y + 190.0, w * 0.38, 24.0],
            slot2: [x + 12.0 + w * 0.38 + 8.0, y + 190.0, w * 0.38, 24.0],
            clear: [x + w - 84.0, y + 190.0, 72.0, 24.0],
        }
    }

    fn key_rect(&self, index: usize) -> Option<[f32; 4]> {
        let row = ROW_STARTS.iter().rposition(|start| index >= *start)?;
        let col = (index - ROW_STARTS[row]) as f32;
        let (x_off, width) = if row == 4 {
            (ROW_INDENT[row] * self.cell_w, self.cell_w * 5.0)
        } else {
            ((ROW_INDENT[row] + col) * self.cell_w, self.cell_w - 3.0)
        };
        Some([
            self.origin[0] + x_off,
            self.origin[1] + row as f32 * (self.cell_h + 3.0),
            width,
            self.cell_h,
        ])
    }

    fn key_at(&self, mouse: [f32; 2]) -> Option<usize> {
        (0..TYPEWRITER_KEYS.len())
            .find(|&i| self.key_rect(i).is_some_and(|rect| in_rect(mouse, rect)))
    }
}

impl LinkedTypewriter {
    pub(super) fn new(
        vessel_id: u64,
        block_index: u32,
        held_item: String,
        frequencies: Vec<[String; 2]>,
    ) -> Self {
        let mut frequencies = frequencies;
        frequencies.resize_with(TYPEWRITER_KEYS.len(), || [String::new(), String::new()]);
        frequencies.truncate(TYPEWRITER_KEYS.len());
        Self {
            vessel_id,
            block_index,
            held_item,
            frequencies,
            selected: 0,
            physical: BTreeSet::new(),
            pointer: None,
            sent: BTreeSet::new(),
        }
    }

    fn key_msg(&self, key: u8, pressed: bool) -> ClientMsg {
        ClientMsg::TypewriterKey {
            vessel_id: self.vessel_id,
            block_index: self.block_index,
            key,
            pressed,
        }
    }

    fn union(&self) -> BTreeSet<u8> {
        let mut union = self.physical.clone();
        if let Some(key) = self.pointer {
            union.insert(key);
        }
        union
    }

    /// Messages for keys whose held state changed since the last sync.
    fn sync_messages(&mut self) -> Vec<ClientMsg> {
        let union = self.union();
        let mut msgs = Vec::new();
        for &key in union.difference(&self.sent) {
            msgs.push(self.key_msg(key, true));
        }
        for &key in self.sent.difference(&union) {
            msgs.push(self.key_msg(key, false));
        }
        self.sent = union;
        msgs
    }

    pub(super) fn poll(&mut self, host: &dyn ClientHost) -> Vec<ClientMsg> {
        self.physical = TYPEWRITER_KEYS
            .iter()
            .enumerate()
            .filter(|(_, (name, _))| host.is_key_down(name))
            .map(|(i, _)| i as u8)
            .collect();
        self.sync_messages()
    }

    pub(super) fn target(&self) -> (u64, u32) {
        (self.vessel_id, self.block_index)
    }

    pub(super) fn close(mut self, outbox: &mut Vec<ClientMsg>) {
        outbox.extend(self.release_all());
        outbox.push(ClientMsg::CloseTypewriter {
            vessel_id: self.vessel_id,
            block_index: self.block_index,
        });
    }

    fn release_all(&mut self) -> Vec<ClientMsg> {
        self.physical.clear();
        self.pointer = None;
        self.sync_messages()
    }

    pub(super) fn mouse_click(&mut self, screen: [f32; 2], mouse: [f32; 2]) -> ClickOutcome {
        let layout = Layout::new(screen);
        if in_rect(mouse, layout.close) || !in_rect(mouse, layout.panel) {
            return ClickOutcome {
                msgs: Vec::new(),
                close: true,
            };
        }
        if let Some(index) = layout.key_at(mouse) {
            self.selected = index;
            self.pointer = Some(index as u8);
            let msgs = self.sync_messages();
            return ClickOutcome { msgs, close: false };
        }
        if in_rect(mouse, layout.slot1) {
            return ClickOutcome {
                msgs: self.assign_slot(0),
                close: false,
            };
        }
        if in_rect(mouse, layout.slot2) {
            return ClickOutcome {
                msgs: self.assign_slot(1),
                close: false,
            };
        }
        if in_rect(mouse, layout.clear) {
            self.frequencies[self.selected] = [String::new(), String::new()];
            let msgs = [0_u8, 1]
                .into_iter()
                .map(|slot| self.frequency_msg(slot, ""))
                .collect();
            return ClickOutcome { msgs, close: false };
        }
        ClickOutcome {
            msgs: Vec::new(),
            close: false,
        }
    }

    pub(super) fn mouse_release(&mut self) -> Vec<ClientMsg> {
        self.pointer = None;
        self.sync_messages()
    }

    fn frequency_msg(&self, slot: u8, item_id: &str) -> ClientMsg {
        ClientMsg::SetTypewriterFrequency {
            vessel_id: self.vessel_id,
            block_index: self.block_index,
            key: self.selected as u8,
            slot,
            item_id: item_id.to_owned(),
        }
    }

    fn assign_slot(&mut self, slot: usize) -> Vec<ClientMsg> {
        if !valid_typewriter_frequency(&self.held_item) {
            return Vec::new();
        }
        self.frequencies[self.selected][slot] = self.held_item.clone();
        vec![self.frequency_msg(slot as u8, &self.held_item)]
    }

    pub(super) fn render(
        &self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
    ) {
        let layout = Layout::new(draw.size());
        let tr = |suffix: &str| {
            let key = format!("tachyon_aeronautics.typewriter.{suffix}");
            host.translate(&key).unwrap_or(key)
        };
        let [x, y, w, _] = layout.panel;
        draw_box(draw, layout.panel, PANEL_BG, BRASS);
        draw_button(
            draw,
            layout.close,
            "X",
            BTN_CLOSE,
            in_rect(mouse, layout.close),
        );
        let title = if self.vessel_id == 0 {
            tr("title")
        } else {
            format!("{} #{}", tr("title"), self.vessel_id)
        };
        draw.text(&title, [x + 10.0, y + 10.0], TEXT_LIGHT, true);
        let held = if self.held_item.is_empty() {
            tr("no_held")
        } else {
            format!("{}: {}", tr("held"), short_id(&self.held_item))
        };
        let held_w = draw.text_width(&held);
        draw.text(&held, [x + w - 44.0 - held_w, y + 10.0], TEXT_MUTED, false);

        let pressed = self.union();
        for (index, (_, label)) in TYPEWRITER_KEYS.iter().enumerate() {
            let Some(rect) = layout.key_rect(index) else {
                continue;
            };
            let is_pressed = pressed.contains(&(index as u8));
            let bg = if is_pressed { BAR_FILL } else { BTN_NEUTRAL };
            let border = if index == self.selected {
                BRASS
            } else {
                0xFF_6E5333
            };
            draw_box(draw, rect, bg, border);
            let tw = draw.text_width(label);
            draw.text(
                label,
                [
                    rect[0] + (rect[2] - tw) * 0.5,
                    rect[1] + (rect[3] - 8.0) * 0.5,
                ],
                TEXT_LIGHT,
                true,
            );
            let configured = self.frequencies[index].iter().any(|id| !id.is_empty());
            if configured {
                draw.fill([rect[0] + rect[2] - 7.0, rect[1] + 2.0, 4.0, 4.0], BRASS);
            }
        }

        let key_label = TYPEWRITER_KEYS[self.selected].1;
        let selected_line = format!("{}: {}", tr("key"), key_label);
        draw.text(&selected_line, [x + 12.0, y + 172.0], TEXT_MUTED, false);
        self.draw_slot(
            draw,
            &tr("freq1"),
            layout.slot1,
            &self.frequencies[self.selected][0],
        );
        self.draw_slot(
            draw,
            &tr("freq2"),
            layout.slot2,
            &self.frequencies[self.selected][1],
        );
        draw_button(
            draw,
            layout.clear,
            &tr("clear"),
            BTN_NEUTRAL,
            in_rect(mouse, layout.clear),
        );
        draw.text(&tr("hint"), [x + 12.0, y + 224.0], TEXT_MUTED, false);
    }

    fn draw_slot(&self, draw: &mut dyn DrawContext, label: &str, rect: [f32; 4], item_id: &str) {
        draw_box(draw, rect, SLOT_BG, 0xFF_6E5333);
        draw.text(label, [rect[0] + 6.0, rect[1] - 11.0], TEXT_MUTED, false);
        let shown = if item_id.is_empty() {
            "—".to_owned()
        } else {
            short_id(item_id)
        };
        draw.text(
            &shown,
            [rect[0] + 6.0, rect[1] + (rect[3] - 8.0) * 0.5],
            TEXT_LIGHT,
            true,
        );
    }
}

fn short_id(id: &str) -> String {
    let tail = id.rsplit(':').next().unwrap_or(id);
    if tail.len() > 20 {
        format!("{}…", &tail[..19])
    } else {
        tail.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen_with_held() -> LinkedTypewriter {
        LinkedTypewriter::new(7, 3, "minecraft:redstone".into(), Vec::new())
    }

    #[test]
    fn pointer_press_release_and_physical_keys_union_without_double_sends() {
        let screen_size = [640.0, 360.0];
        let layout = Layout::new(screen_size);
        let mut screen = screen_with_held();
        let q = layout.key_rect(10).unwrap();

        let down = screen.mouse_click(screen_size, [q[0] + 2.0, q[1] + 2.0]);
        assert!(!down.close);
        assert_eq!(down.msgs.len(), 1);
        assert!(matches!(
            down.msgs[0],
            ClientMsg::TypewriterKey {
                key: 10,
                pressed: true,
                ..
            }
        ));
        assert_eq!(screen.selected, 10);

        // Physical state joining while the pointer holds sends nothing new.
        screen.physical.insert(10);
        assert!(screen.sync_messages().is_empty());
        // Pointer release while still physically held keeps the key down.
        assert!(screen.mouse_release().is_empty());
        screen.physical.remove(&10);
        let up = screen.sync_messages();
        assert_eq!(up.len(), 1);
        assert!(matches!(
            up[0],
            ClientMsg::TypewriterKey {
                key: 10,
                pressed: false,
                ..
            }
        ));
    }

    #[test]
    fn frequency_slots_copy_the_held_item_and_clear_both() {
        let screen_size = [640.0, 360.0];
        let layout = Layout::new(screen_size);
        let mut screen = screen_with_held();
        screen.selected = 12;

        let slot1 = layout.slot1;
        let assigned = screen.mouse_click(screen_size, [slot1[0] + 3.0, slot1[1] + 3.0]);
        assert_eq!(screen.frequencies[12][0], "minecraft:redstone");
        assert!(matches!(
            assigned.msgs.as_slice(),
            [ClientMsg::SetTypewriterFrequency { key: 12, slot: 0, item_id, .. }] if item_id == "minecraft:redstone"
        ));

        let clear = layout.clear;
        let cleared = screen.mouse_click(screen_size, [clear[0] + 3.0, clear[1] + 3.0]);
        assert_eq!(screen.frequencies[12], [String::new(), String::new()]);
        assert_eq!(cleared.msgs.len(), 2);

        let outside = screen.mouse_click(screen_size, [1.0, 1.0]);
        assert!(outside.close);
    }

    #[test]
    fn release_all_reports_every_held_key_once() {
        let mut screen = screen_with_held();
        screen.physical.insert(0);
        screen.pointer = Some(36);
        assert_eq!(screen.sync_messages().len(), 2);
        let released = screen.release_all();
        assert_eq!(released.len(), 2);
        assert!(
            released
                .iter()
                .all(|m| matches!(m, ClientMsg::TypewriterKey { pressed: false, .. }))
        );
        assert!(screen.release_all().is_empty());
        screen.physical.insert(1);
        screen.sync_messages();
        let mut outbox = Vec::new();
        screen.close(&mut outbox);
        assert!(matches!(
            outbox.as_slice(),
            [
                ClientMsg::TypewriterKey {
                    key: 1,
                    pressed: false,
                    ..
                },
                ClientMsg::CloseTypewriter {
                    vessel_id: 7,
                    block_index: 3
                }
            ]
        ));
    }
}
