//! A held assembler owns pointer motion until release. No attack/use mapping is
//! synthesized, so key repeats cannot operate a second assembler after transfer.
use super::*;
use glam::{DVec3, Mat4, Vec3};
use mod_aeronautics::assembler::{self, Pull, Target};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pointer {
    Mouse,
    Control,
    #[cfg(target_os = "android")]
    Touch,
}

const MOUSE_TRAVEL: f32 = 84.;

pub(super) struct HeldAssembler {
    pull: Pull,
    owner: Pointer,
}

impl Game<'_> {
    pub(super) fn assembler_target(&self) -> Option<Target> {
        if self.spectator()
            || self.sleeping.is_some()
            || !assembler::can_pull(
                self.held().map_or("", |s| &*s.item),
                self.tachyon_sneaking(),
            )
        {
            return None;
        }
        let (eye, dir) = self.aim()?;
        let hit = self.clip_targeting_ray(eye, dir, self.reach());
        let limit = hit.as_ref().map_or(self.reach(), |h| {
            DVec3::from_array(h.point).distance(DVec3::from_array(eye))
        });
        let terrain = hit.map(|h| (h.pos, &*self.block_name(h.pos) == assembler::ID));
        let dim = self
            .remote
            .as_ref()
            .map(|r| r.level.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.dim.id());
        // Do not take Use from a nearer entity, including a touch aimed off-centre.
        let aboard = mod_aeronautics::solid::has_vessels_in(dim);
        if !aboard && !terrain.is_some_and(|(_, is_handle)| is_handle) {
            return None;
        }
        let (limit, terrain) = match self.pick_entity_hit_at() {
            Some((d, _)) if d < limit => (d, None),
            _ => (limit, terrain),
        };
        assembler::target(
            dim,
            self.frame_world_partial_tick(),
            eye,
            dir,
            limit,
            terrain,
        )
    }

    pub(super) fn assembler_mouse(&mut self, button: MouseButton, down: bool) -> bool {
        self.assembler_button(button, down, Pointer::Mouse)
    }

    pub(super) fn control_assembler(&mut self, button: MouseButton, down: bool) -> bool {
        self.assembler_button(button, down, Pointer::Control)
    }

    fn assembler_button(&mut self, button: MouseButton, down: bool, owner: Pointer) -> bool {
        if button != MouseButton::Right {
            return false;
        }
        if !down {
            return self
                .assembler_pull
                .take_if(|held| held.owner == owner)
                .is_some();
        }
        if self.assembler_pull.is_none() {
            self.assembler_pull = self.assembler_target().map(|target| HeldAssembler {
                pull: Pull::new(target),
                owner,
            });
        }
        self.assembler_pull.is_some()
    }

    #[cfg(target_os = "android")]
    pub(super) fn begin_touch_assembler(&mut self, target: Target) -> bool {
        if self.assembler_pull.is_some() {
            return false;
        }
        self.assembler_pull = Some(HeldAssembler {
            pull: Pull::new(target),
            owner: Pointer::Touch,
        });
        true
    }

    #[cfg(target_os = "android")]
    pub(super) fn end_touch_assembler(&mut self) {
        self.assembler_pull
            .take_if(|held| held.owner == Pointer::Touch);
    }

    /// Live and recorded mouse deltas must follow the same path.
    pub(super) fn captured_motion(&mut self, x: f64, y: f64) {
        if !self.drag_assembler(x as f32, y as f32, MOUSE_TRAVEL, Pointer::Mouse) {
            self.mouse.on_move(0.0, 0.0, x, y, true, true);
        }
        self.last_input = Instant::now();
    }

    pub(super) fn drag_control_assembler(&mut self, dx: f64, dy: f64) -> bool {
        self.drag_assembler(dx as f32, dy as f32, MOUSE_TRAVEL, Pointer::Control)
    }

    #[cfg(target_os = "android")]
    pub(super) fn drag_touch_assembler(&mut self, dx: f32, dy: f32, dp: f32) {
        self.drag_assembler(dx, dy, assembler::TOUCH_TRAVEL_DP * dp, Pointer::Touch);
    }

    fn drag_assembler(&mut self, dx: f32, dy: f32, travel: f32, owner: Pointer) -> bool {
        let Some(held) = self.assembler_pull.as_mut().filter(|p| p.owner == owner) else {
            return false;
        };
        let previous = held.pull.fraction();
        let message = held.pull.motion(dx, dy, travel);
        if let Some((event, pitch)) = held.pull.detent(previous) {
            let cue = mod_api::SoundPlay::ui(event)
                .with_volume(0.5)
                .with_pitch(pitch);
            let _ = self.play_local_sound(&cue, 0);
        }
        if let Some(msg) = message {
            let _ = self.send_payload_to_server(
                &mod_api::PayloadId(mod_aeronautics::net::PAYLOAD_ID.into()),
                mod_api::PayloadBytes(msg.encode()),
            );
        }
        true
    }

    /// PhysicsAssemblerGUIHandler.renderOverlay: a vertical lever track next to the reticle.
    /// Completing the stroke sends a request. Only the server announces success or failure.
    pub(super) fn draw_assembler_progress(&self, batch: &mut HudBatch, w: i32, h: i32) {
        let Some(held) = &self.assembler_pull else {
            return;
        };
        let atlas = &self.gui.atlas;
        let Some([x, y, scale]) = assembler::track_layout(w, h) else {
            return;
        };
        let value = held.pull.fraction();
        if let Some(sheet) = atlas.sprites.get("simulated:gui/assembler").copied() {
            let du = (sheet.u1 - sheet.u0) / 32.;
            let dv = (sheet.v1 - sheet.v0) / 32.;
            for ([u, v, width, height], [dx, dy]) in assembler::track_parts(value) {
                let mut part = sheet;
                part.u0 += du * u;
                part.v0 += dv * v;
                part.u1 = part.u0 + du * width;
                part.v1 = part.v0 + dv * height;
                batch.rect_uv(
                    x + dx * scale,
                    y + dy * scale,
                    width * scale,
                    height * scale,
                    part,
                    u32::MAX,
                );
            }
        } else {
            // Minimal content packs may lack the optional sheet.
            let mut fill = |dx: f32, dy: f32, width: f32, height: f32, color| {
                batch.fill(
                    atlas,
                    x + dx * scale,
                    y + dy * scale,
                    width * scale,
                    height * scale,
                    color,
                );
            };
            fill(0., 0., 14., 72., rgba(48, 37, 31, 235));
            fill(5., 4., 4., 64., rgba(10, 10, 10, 245));
            for i in 0..=4 {
                fill(1., 9. + 13. * i as f32, 3., 2., rgba(235, 184, 88, 255));
            }
            let top = 54. - 51. * value;
            fill(-2., top, 18., 14., rgba(146, 83, 33, 255));
            fill(-1., top + 1., 16., 9., rgba(247, 200, 103, 255));
        }
        // The matching server feedback replaces this hint after the gesture ends.
        let key = if held.pull.progress() >= 1. {
            "tachyon_aeronautics.assembler.pending"
        } else if held.pull.target.vessel_id == 0 {
            "tachyon_aeronautics.assembler.assemble"
        } else {
            "tachyon_aeronautics.assembler.disassemble"
        };
        let text = horizon_client::lang::get(key);
        let width = HudBatch::text_width(atlas, &text);
        if width + 8. <= w as f32 && y >= 15. {
            let left = ((w as f32 - width) * 0.5).floor();
            batch.fill(
                atlas,
                left - 3.,
                y - 14.,
                width + 6.,
                12.,
                rgba(29, 23, 20, 186),
            );
            batch.text(atlas, &text, left, y - 12., rgba(255, 222, 142, 255), true);
        }
    }

    pub(super) fn draw_assembler(
        &self,
        target: Target,
        sid: BlockStateId,
        block: Mat4,
        light: u32,
        out: &mut Vec<horizon_client::mesher::Vertex>,
    ) -> bool {
        let catalog = &self.pack.render.model_catalog;
        let (Some(base), Some(lever)) = (
            catalog.standalone(assembler::BASE),
            catalog.standalone(assembler::LEVER),
        ) else {
            return false;
        };
        if base.faces.is_empty() || lever.faces.is_empty() {
            return false;
        }
        let Ok(models) = catalog.collect_seeded(sid, 42) else {
            return false;
        };
        let Some((variant, _)) = models.first() else {
            return false;
        };
        let rows =
            horizon_assets::bake::BlockModelTransform::new(variant.rotations, false).matrix_rows();
        let mount =
            horizon_client::world_geometry::row_major_3x4(rows.as_flattened().try_into().unwrap());
        let center = Mat4::from_translation(Vec3::splat(0.5));
        let back = Mat4::from_translation(Vec3::splat(-0.5));
        let joint = block * center * mount;
        let angle = assembler::angle(self.assembler_pull.as_ref().map(|held| &held.pull), target);
        self.baked_model_vertices([base], joint * back, |_| light, true, |_| None, out);
        self.baked_model_vertices(
            [lever],
            joint
                * Mat4::from_translation(Vec3::Y * (assembler::LEVER_PIVOT_Y - 0.5))
                * Mat4::from_rotation_x(angle)
                * Mat4::from_translation(Vec3::new(-0.5, -assembler::LEVER_PIVOT_Y, -0.5)),
            |_| light,
            true,
            |_| None,
            out,
        );
        true
    }

    pub(super) fn draw_dock(
        &self,
        sid: BlockStateId,
        travel: Option<f32>,
        block: Mat4,
        light: u32,
        out: &mut Vec<horizon_client::mesher::Vertex>,
    ) -> bool {
        let catalog = &self.pack.render.model_catalog;
        let Some([idle, lit, lower, plate]) = catalog.docking_parts() else {
            return false;
        };
        let Some(state) = self.pack.assets.registry.state(sid) else {
            return false;
        };
        let enabled = |key: &str| state.properties.get(key).is_some_and(|v| v == "true");
        let base = if enabled("powered") { lit } else { idle };
        let distance = travel.unwrap_or(if enabled("extended") { 1. } else { 0. });
        let Ok(models) = catalog.collect_seeded(sid, 42) else {
            return false;
        };
        let Some((variant, _)) = models.first() else {
            return false;
        };
        let rows =
            horizon_assets::bake::BlockModelTransform::new(variant.rotations, false).matrix_rows();
        let mount =
            horizon_client::world_geometry::row_major_3x4(rows.as_flattened().try_into().unwrap());
        let joint = block * Mat4::from_translation(Vec3::splat(0.5)) * mount;
        for (model, offset) in [(base, 0.), (lower, distance * 0.5), (plate, distance)] {
            let pose = joint * Mat4::from_translation(Vec3::Y * offset - Vec3::splat(0.5));
            self.baked_model_vertices([model], pose, |_| light, true, |_| None, out);
        }
        true
    }

    pub(super) fn assembler_geometry(
        &self,
        camera: DVec3,
        dock_travel: &std::collections::HashMap<(u64, [i32; 3]), f32>,
        out: &mut Vec<horizon_client::mesher::Vertex>,
    ) {
        let Some(r) = self.renderer.as_ref() else {
            return;
        };
        let catalog = &self.pack.render.model_catalog;
        let docks = catalog.docking_parts().is_some();
        if catalog.standalone(assembler::BASE).is_none() && !docks {
            return;
        }
        for &(pos, id) in r.visible_block_entities(self.settings.chunk_fade) {
            let sid = BlockStateId(id);
            let name = &*self.res.facts().get(sid).name;
            let dock = docks && name == "simulated:docking_connector";
            if name != assembler::ID && !dock {
                continue;
            }
            let origin = DVec3::from_array(pos.map(f64::from));
            let light = horizon_client::block_entity_render::vertex_light(
                self.sample_vessel_block_light(origin + DVec3::splat(0.5)),
            );
            let block = Mat4::from_translation((origin - camera).as_vec3());
            if dock {
                self.draw_dock(sid, dock_travel.get(&(0, pos)).copied(), block, light, out);
            } else {
                self.draw_assembler(Target { vessel_id: 0, pos }, sid, block, light, out);
            }
        }
    }
}
