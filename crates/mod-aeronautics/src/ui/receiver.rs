//! Modulating Linked Receiver. Coordinates belong to the 182 x 99
//! Simulated sheet. Pointer input is converted back to those same GUI pixels.
use super::{ClientHost, ClientMsg, DrawContext, Identifier, fit_label, in_rect, tex};
use crate::net::ReceiverReading;
use crate::server::receiver::{MODULATING, RANGE_LIMIT, closest};
use mod_api::{Scene, SceneBlock, SceneBlockEntity, SceneView, Tag, Text};

const SHEET: &str = "simulated:gui/modulating_linked_receiver";
const CONFIRM: [f32; 4] = [149., 75., 18., 18.];
const FIELDS: [[f32; 4]; 2] = [[55., 47., 26., 16.], [132., 47., 26., 16.]];

#[derive(Debug, Copy, Clone)]
struct Layout {
    x: f32,
    y: f32,
    scale: f32,
    preview: bool,
}

impl Layout {
    fn new([w, h]: [f32; 2]) -> Self {
        let scale = ((w - 4.) / 182.).min((h - 4.) / 99.).clamp(0.01, 1.);
        let preview = w >= 250. * scale;
        Self {
            x: ((w - 182. * scale) / 2. - if preview { 20. * scale } else { 0. }).floor(),
            y: ((h - 99. * scale) / 2.).floor(),
            scale,
            preview,
        }
    }

    fn rect(self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        [
            self.x + x * self.scale,
            self.y + y * self.scale,
            w * self.scale,
            h * self.scale,
        ]
    }

    fn point(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [(x - self.x) / self.scale, (y - self.y) / self.scale]
    }

    fn blit(self, draw: &mut dyn DrawContext, src: [f32; 4], x: f32, y: f32, tint: Option<u32>) {
        draw.sprite(SHEET, src, self.rect([x, y, src[2], src[3]]), tint);
    }
}

// Like the plates in the world, the graph gives nearby transmitters more room.
fn marker(distance: f32) -> f32 {
    let d = distance.clamp(1., RANGE_LIMIT as f32) - 1.;
    37. + (119. * d * 275. / (255. * (20. + d))).round()
}

fn field(at: [f32; 2]) -> Option<usize> {
    FIELDS.iter().position(|&rect| in_rect(at, rect))
}

#[derive(Debug)]
enum Drag {
    Field {
        index: usize,
        start_y: f32,
        value: i32,
    },
    Marker(usize),
}

#[derive(Debug, Clone, Copy)]
enum Source {
    Ground([i32; 3]),
    Vessel { session: u64, closest: f64 },
}

#[derive(Debug)]
pub(super) struct ReceiverRange {
    pub(super) dimension: String,
    source: Source,
    range: [i32; 2],
    sent: [i32; 2],
    distance: [f64; 2],
    powered: bool,
    drag: Option<Drag>,
    idle: u8,
    sound: Option<i32>,
}

impl ReceiverRange {
    pub(super) fn new(dimension: String, pos: [i32; 3], range: [i32; 2], distance: f64) -> Self {
        Self::from_source(
            dimension,
            Source::Ground(pos),
            range,
            ReceiverReading {
                closest: distance,
                powered: false,
            },
        )
    }

    pub(super) fn aboard(
        dimension: String,
        session: u64,
        range: [i32; 2],
        reading: ReceiverReading,
    ) -> Self {
        Self::from_source(
            dimension,
            Source::Vessel {
                session,
                closest: reading.closest,
            },
            range,
            reading,
        )
    }

    fn from_source(
        dimension: String,
        source: Source,
        range: [i32; 2],
        reading: ReceiverReading,
    ) -> Self {
        Self {
            dimension,
            source,
            range,
            sent: range,
            distance: [reading.closest; 2],
            powered: reading.powered,
            drag: None,
            idle: 0,
            sound: None,
        }
    }

    fn set(&mut self, index: usize, value: i32) {
        let n = value.clamp(1, RANGE_LIMIT);
        if self.range[index] == n {
            return;
        }
        self.range[index] = n;
        if self.range[0] > self.range[1] {
            self.range[1 - index] = n;
        }
        self.sound = Some(n);
        self.idle = 0;
    }

    fn pending(&self) -> Option<ClientMsg> {
        (self.range != self.sent).then(|| match self.source {
            Source::Ground(pos) => ClientMsg::SetReceiverRange {
                dimension: self.dimension.clone(),
                pos,
                range: self.range,
            },
            Source::Vessel { session, .. } => ClientMsg::VesselReceiverRange {
                session,
                range: Some(self.range),
            },
        })
    }

    pub(super) fn close(&self, outbox: &mut Vec<ClientMsg>) {
        outbox.extend(self.pending());
        if let Source::Vessel { session, .. } = self.source {
            outbox.push(ClientMsg::VesselReceiverRange {
                session,
                range: None,
            });
        }
    }

    /// Return false when this particular session is no longer valid.
    pub(super) fn update(&mut self, id: u64, reading: Option<ReceiverReading>) -> bool {
        if let Source::Vessel { session, closest } = &mut self.source
            && *session == id
        {
            let Some(reading) = reading else { return false };
            *closest = reading.closest;
            self.powered = reading.powered;
        }
        true
    }

    fn advance(&mut self, target: f64) -> Option<ClientMsg> {
        let old = self.distance[1];
        self.distance = if old == 0. {
            [target; 2]
        } else {
            [old, old + (target - old) / 20.]
        };
        let msg = self.pending()?;
        self.idle += 1;
        if self.idle < 20 {
            return None;
        }
        self.sent = self.range;
        Some(msg)
    }

    pub(super) fn tick(&mut self, host: &dyn ClientHost) -> Option<ClientMsg> {
        // Keep edits local while this screen is open. Incoming NBT still
        // drives the closest-transmitter indicator and powered preview.
        let pos = match self.source {
            Source::Vessel { closest, .. } => return self.advance(closest),
            Source::Ground(pos) => pos,
        };
        let data = host
            .level(host.dimension())
            .and_then(|level| host.block_entity(level, pos))
            .and_then(|entity| entity.data(host));
        if let Some(data) = data.as_ref() {
            self.powered = crate::server::receiver::output(data) > 0;
        }
        self.advance(data.as_ref().map_or(self.distance[1], closest))
    }

    pub(super) fn scroll(&mut self, view: [f32; 2], mouse: [f32; 2], direction: i32, shift: bool) {
        let Some(i) = field(Layout::new(view).point(mouse)) else {
            return;
        };
        self.drag = None;
        let n = self.range[i] + direction * if shift { 10 } else { 1 };
        self.set(i, if shift { n - n % 10 } else { n });
    }

    pub(super) fn click(&mut self, view: [f32; 2], mouse: [f32; 2]) -> bool {
        let [x, y] = Layout::new(view).point(mouse);
        self.drag = if let Some(index) = field([x, y]) {
            Some(Drag::Field {
                index,
                start_y: y,
                value: self.range[index],
            })
        } else if in_rect([x, y], [33., 20., 130., 24.]) {
            let [min, max] = self.range.map(|v| marker(v as f32));
            Some(Drag::Marker(usize::from(x > (min + max) / 2.)))
        } else {
            None
        };
        in_rect([x, y], CONFIRM)
    }

    pub(super) fn cancel_drag(&mut self) {
        self.drag = None;
    }

    pub(super) fn drag(&mut self, view: [f32; 2], mouse: [f32; 2], released: bool) {
        if mouse.iter().all(|v| v.is_finite()) {
            let [x, y] = Layout::new(view).point(mouse);
            match self.drag {
                Some(Drag::Field {
                    index,
                    start_y,
                    value,
                }) => {
                    self.set(index, value.saturating_add((start_y - y).round() as i32));
                }
                Some(Drag::Marker(index)) => {
                    let d = ((x - 37.) / 119.).clamp(0., 1.) * 255.;
                    self.set(index, 1 + (20. * d / (275. - d)).round() as i32);
                }
                None => {}
            }
        }
        if released {
            self.drag = None;
        }
    }

    fn preview(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, layout: Layout) {
        if !layout.preview {
            return;
        }
        let state = format!("{MODULATING}[facing=up,powered={}]", self.powered);
        let (Some(block), Ok(id)) = (
            host.block_state_id(&state),
            Identifier::parse(&format!("{}:modulating_linked_receiver", crate::ID)),
        ) else {
            return;
        };
        let mut entity = SceneBlockEntity::new(id, Default::default());
        for (key, value) in ["MinRange", "MaxRange"].into_iter().zip(self.range) {
            entity.fields.nbt.insert(key.into(), Tag::Int(value));
        }
        let scene = Scene::new(vec![SceneBlock::new([0; 3], block, Some(entity))]);
        let [x, y, w, h] = layout.rect([171., 34., 52., 64.]);
        let view = SceneView::new([0.5, 0.32, 0.5], 63., 22., 40. * layout.scale);
        let _ = draw.draw_scene([x, y, x + w, y + h], &scene, view);
    }

    pub(super) fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        partial: f32,
    ) {
        if let Some(n) = self.sound.take() {
            crate::fx::slider_step(host, n, 1, RANGE_LIMIT);
        }
        let layout = Layout::new(draw.size());
        let at = layout.point(mouse);
        let tr = |key: &str| {
            let fallback = format!("tachyon_aeronautics.receiver.{key}");
            host.translate(&format!("simulated.gui.modulating_linked_receiver.{key}"))
                .or_else(|| host.translate(&fallback))
                .unwrap_or(fallback)
        };
        layout.blit(draw, [0., 0., 182., 99.], 0., 0., None);
        let title = fit_label(draw, &tr("title"), 164. * layout.scale);
        let w = draw.text_width(&title);
        draw.text(
            &title,
            [
                layout.x + (87. * layout.scale - w / 2.).floor(),
                layout.y + 4. * layout.scale,
            ],
            0xFF_592424,
            false,
        );
        for (i, label) in [tr("min"), tr("max")].into_iter().enumerate() {
            let x = 22. + i as f32 * 77.;
            let y = layout.y + 55. * layout.scale - 4.;
            let label = fit_label(draw, &label, 32. * layout.scale);
            draw.text(&label, [layout.x + x * layout.scale, y], 0xFF_FFFFEE, true);
            let value = self.range[i].to_string();
            let width = draw.text_width(&value);
            draw.text(
                &value,
                [layout.x + (x + 46.) * layout.scale - width / 2., y],
                0xFF_FFFFEE,
                true,
            );
        }
        let [min, max] = self.range.map(|n| marker(n as f32));
        if min > 37. {
            layout.blit(draw, [0., 100., min - 37., 16.], 38., 25., None);
        }
        // The drawing API tints a complete sprite. Fade the powered strip by
        // columns between the handles, leaving the dark unpowered lane below.
        for x in min as i32..max as i32 {
            let x = x as f32;
            let alpha = (255. * (max - x - 0.5) / (max - min)).round() as u32;
            layout.blit(
                draw,
                [x - 37., 100., 1., 16.],
                x,
                25.,
                Some((alpha << 24) | 0xFFFFFF),
            );
        }
        for x in [min, max] {
            layout.blit(draw, [193., 4., 3., 20.], x, 23., None);
        }
        let [old, current] = self.distance;
        let distance = old + (current - old) * f64::from(partial.clamp(0., 1.));
        if distance < f64::from(RANGE_LIMIT) {
            layout.blit(draw, [188., 4., 4., 4.], marker(distance as f32), 16., None);
        }
        let bg = tex::button_background(true, in_rect(at, CONFIRM), false, false);
        for b in tex::icon_button(149, 75, false, bg, tex::I_CONFIRM) {
            draw.sprite(&b.sprite, b.src, layout.rect(b.dst), b.tint());
        }
        self.preview(host, draw, layout);
        if self.drag.is_none()
            && let Some(i) = field(at)
        {
            let title = if i == 0 {
                tr("minimum_range")
            } else {
                tr("maximum_range")
            };
            let _ = draw.gui_tooltip(&[Text::literal(title)], mouse);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::ServerMsg;

    const DIM: &str = "minecraft:overworld";

    #[test]
    fn receiver_messages_require_two_ordered_inclusive_endpoints_and_a_finite_distance() {
        let pos = [-17, -44, 99];
        let edit = |range| ClientMsg::SetReceiverRange {
            dimension: DIM.into(),
            pos,
            range,
        };
        let open = |range, closest| ServerMsg::OpenReceiverRange {
            dimension: DIM.into(),
            pos,
            range,
            closest,
        };
        for range in [
            [1, 1],
            [8, 64],
            [256, 256],
            [1, 256],
            [0, 1],
            [1, 257],
            [15, 8],
        ] {
            let valid = matches!(range, [1, 1] | [8, 64] | [256, 256] | [1, 256]);
            let mut sent = edit(range).encode();
            assert_eq!(ClientMsg::decode(&sent), valid.then_some(edit(range)));
            assert!(ClientMsg::decode(&sent[..sent.len() - 1]).is_none());
            sent.push(0);
            assert!(ClientMsg::decode(&sent).is_none());
            let mut received = open(range, 3.75).encode();
            assert_eq!(
                ServerMsg::decode(&received),
                valid.then_some(open(range, 3.75))
            );
            assert!(ServerMsg::decode(&received[..received.len() - 1]).is_none());
            received.push(0);
            assert!(ServerMsg::decode(&received).is_none());
        }
        for distance in [-1., 256.001, f64::INFINITY, f64::NAN] {
            assert!(ServerMsg::decode(&open([1, 256], distance).encode()).is_none());
        }
    }

    #[test]
    fn a_vessel_dial_refreshes_the_preview_without_replacing_the_pending_limits() {
        let reading = ReceiverReading {
            closest: 18.,
            powered: true,
        };
        let mut editor = ReceiverRange::aboard(DIM.into(), 7, [8, 64], reading);
        editor.set(1, 37);
        assert!(editor.update(1, None));
        assert!(editor.update(
            7,
            Some(ReceiverReading {
                closest: 95.,
                powered: false
            })
        ));
        assert!(!editor.powered);
        assert!(matches!(
            editor.source,
            Source::Vessel {
                session: 7,
                closest: 95.
            }
        ));
        let mut outbox = Vec::new();
        editor.close(&mut outbox);
        assert_eq!(
            outbox,
            [
                ClientMsg::VesselReceiverRange {
                    session: 7,
                    range: Some([8, 37])
                },
                ClientMsg::VesselReceiverRange {
                    session: 7,
                    range: None
                },
            ]
        );
        for msg in outbox {
            let mut bytes = msg.encode();
            assert_eq!(ClientMsg::decode(&bytes), Some(msg));
            assert!(ClientMsg::decode(&bytes[..bytes.len() - 1]).is_none());
            bytes.push(0);
            assert!(ClientMsg::decode(&bytes).is_none());
        }
        assert!(!editor.update(7, None));
        for msg in [
            ServerMsg::OpenVesselReceiver {
                session: 7,
                dimension: DIM.into(),
                range: [8, 37],
                reading,
            },
            ServerMsg::VesselReceiverUpdate {
                session: 7,
                reading: Some(reading),
            },
            ServerMsg::VesselReceiverUpdate {
                session: 7,
                reading: None,
            },
        ] {
            let mut bytes = msg.encode();
            assert_eq!(ServerMsg::decode(&bytes), Some(msg));
            assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());
            *bytes.last_mut().unwrap() = 2;
            assert!(ServerMsg::decode(&bytes).is_none());
        }
        assert!(
            ClientMsg::decode(
                &ClientMsg::VesselReceiverRange {
                    session: 0,
                    range: None
                }
                .encode()
            )
            .is_none()
        );
        for closest in [f64::NAN, f64::INFINITY, -1., 257.] {
            let msg = ServerMsg::VesselReceiverUpdate {
                session: 7,
                reading: Some(ReceiverReading {
                    closest,
                    powered: true,
                }),
            };
            assert!(ServerMsg::decode(&msg.encode()).is_none());
        }
    }

    #[test]
    fn scroll_couples_both_limits_and_saves_once_after_twenty_quiet_ticks() {
        let mut editor = ReceiverRange::new(DIM.into(), [1, 2, 3], [8, 9], 0.);
        let view = [320., 180.];
        let layout = Layout::new(view);
        let min = [layout.x + 68., layout.y + 55.];
        let max = [layout.x + 145., layout.y + 55.];
        editor.scroll(view, [0.; 2], 1, false);
        assert_eq!(editor.pending(), None);
        editor.scroll(view, min, 1, true);
        assert_eq!(editor.range, [10, 10]);
        assert_eq!(editor.advance(25.), None);
        assert_eq!(editor.distance, [25., 25.]);
        assert_eq!(editor.advance(45.), None);
        assert_eq!(editor.distance, [25., 26.]);
        editor.scroll(view, max, -1, false);
        let edit = Some(ClientMsg::SetReceiverRange {
            dimension: DIM.into(),
            pos: [1, 2, 3],
            range: [9, 9],
        });
        assert_eq!(editor.pending(), edit);
        for _ in 0..19 {
            assert_eq!(editor.advance(45.), None);
        }
        assert_eq!(editor.advance(45.), edit);
        assert_eq!(editor.pending(), None);
        for _ in 0..20 {
            assert_eq!(editor.advance(45.), None);
        }
    }

    #[test]
    fn compact_receiver_drag_and_confirm_stay_inside_the_same_sheet() {
        assert_eq!([marker(1.), marker(256.)], [37., 156.]);
        for view in [[128., 80.], [192., 96.], [320., 180.], [640., 360.]] {
            let layout = Layout::new(view);
            let [x, y, w, h] = layout.rect([0., 0., 182., 99.]);
            assert!(x >= 0. && y >= 0. && x + w <= view[0] && y + h <= view[1]);
            let mouse = |x: f32, y: f32| [layout.x + x * layout.scale, layout.y + y * layout.scale];
            let mut editor = ReceiverRange::new(DIM.into(), [1, 2, 3], [8, 64], 256.);
            assert!(!editor.click(view, mouse(68., 55.)));
            editor.drag(view, mouse(68., 48.), true);
            assert_eq!(editor.range, [15, 64]);
            assert!(!editor.click(view, mouse(marker(64.), 32.)));
            editor.drag(view, mouse(160., 32.), true);
            assert_eq!(editor.range, [15, 256]);
            assert!(!editor.click(view, mouse(marker(15.), 32.)));
            editor.drag(view, mouse(34., 32.), true);
            assert_eq!(editor.range, [1, 256]);
            editor.drag(view, mouse(90., 32.), false);
            assert_eq!(editor.range, [1, 256]);
            assert!(editor.click(view, mouse(158., 84.)));
            let mut ui = super::super::UiState::default();
            ui.active = Some(super::super::ActiveUi::Receiver(editor));
            ui.close_active();
            ui.close_active();
            assert_eq!(
                ui.outbox,
                [ClientMsg::SetReceiverRange {
                    dimension: DIM.into(),
                    pos: [1, 2, 3],
                    range: [1, 256]
                }]
            );
        }
    }
}
