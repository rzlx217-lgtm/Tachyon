//! A held assembler owns pointer motion until release. No attack/use mapping is
//! synthesized, so key repeats cannot operate a second assembler after transfer.
use super::*;
use glam::{DVec3, Mat4, Vec3};
use mod_aeronautics::assembler::{self, Pull, Target};

pub(super) struct HeldAssembler {
    pull: Pull,
    touch: bool,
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
        if button != MouseButton::Right {
            return false;
        }
        if !down {
            return self.assembler_pull.take_if(|held| !held.touch).is_some();
        }
        if self.assembler_pull.is_none() {
            self.assembler_pull = self.assembler_target().map(|target| HeldAssembler {
                pull: Pull::new(target),
                touch: false,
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
            touch: true,
        });
        true
    }

    #[cfg(target_os = "android")]
    pub(super) fn end_touch_assembler(&mut self) {
        self.assembler_pull.take_if(|held| held.touch);
    }

    /// Live and recorded mouse deltas must follow the same path.
    pub(super) fn captured_motion(&mut self, x: f64, y: f64) {
        if !self.drag_assembler(x as f32, y as f32, 84., false) {
            self.mouse.on_move(0.0, 0.0, x, y, true, true);
        }
        self.last_input = Instant::now();
    }

    pub(super) fn drag_assembler(&mut self, dx: f32, dy: f32, travel: f32, touch: bool) -> bool {
        let Some(held) = self.assembler_pull.as_mut().filter(|p| p.touch == touch) else {
            return false;
        };
        if let Some(msg) = held.pull.motion(dx, dy, travel) {
            let _ = self.send_payload_to_server(
                &mod_api::PayloadId(mod_aeronautics::net::PAYLOAD_ID.into()),
                mod_api::PayloadBytes(msg.encode()),
            );
        }
        true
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
            joint * Mat4::from_rotation_x(angle) * back,
            |_| light,
            true,
            |_| None,
            out,
        );
        true
    }

    pub(super) fn assembler_geometry(
        &self,
        camera: DVec3,
        out: &mut Vec<horizon_client::mesher::Vertex>,
    ) {
        let Some(r) = self.renderer.as_ref() else {
            return;
        };
        if self
            .pack
            .render
            .model_catalog
            .standalone(assembler::BASE)
            .is_none()
        {
            return;
        }
        for &(pos, id) in r.visible_block_entities(self.settings.chunk_fade) {
            let sid = BlockStateId(id);
            if &*self.res.facts().get(sid).name != assembler::ID {
                continue;
            }
            let origin = DVec3::from_array(pos.map(f64::from));
            let light = horizon_client::block_entity_render::vertex_light(
                self.sample_vessel_block_light(origin + DVec3::splat(0.5)),
            );
            self.draw_assembler(
                Target { vessel_id: 0, pos },
                sid,
                Mat4::from_translation((origin - camera).as_vec3()),
                light,
                out,
            );
        }
    }
}
