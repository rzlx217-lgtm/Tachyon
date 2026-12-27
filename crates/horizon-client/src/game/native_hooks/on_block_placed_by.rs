use super::*;

impl Game<'_> {
    /// `BlockItemExtension.onBlockPlacedBy`: once the block's final state,
    /// stack data and `Block.setPlacedBy` companions exist, before consumption.
    pub(in crate::game) fn native_on_block_placed_by(
        &mut self,
        call: super::fire::OnBlockPlacedByCall<'_>,
    ) {
        self.fire_on_block_placed_by(call);
    }

    /// Dispatch only for this stack's subscribers, without converting an
    /// unobserved stack or constructing a placement event.
    pub(in crate::game) fn block_item_placed(
        &mut self,
        stack: &ItemStack,
        placer: Option<mod_api::PlayerRef>,
        pos: BlockPos,
        ctx: &PlaceContext,
    ) {
        if &*stack.item == mod_farmers_delight::pot::MENU
            && self.is_logical_server()
            && self.fd_block([pos.x, pos.y, pos.z]) == mod_farmers_delight::pot::MENU
        {
            let pot = horizon_client::crafting::delight::placed_pot(stack);
            self.fd_store_pot([pos.x, pos.y, pos.z], pot);
        }
        if &*stack.item == horizon_client::crafting::delight::skillet::ITEM
            && self.is_logical_server()
            && self.fd_block([pos.x, pos.y, pos.z]) == &*stack.item
        {
            self.fd_place_skillet([pos.x, pos.y, pos.z], stack);
        }
        if &*stack.item == "farmersdelight:full_tatami_mat" {
            self.fd_place_mat_head(pos);
        }
        if &*stack.item == "farmersdelight:tatami" && !ctx.sneaking {
            self.fd_pair_tatami(pos);
        }
        if !mod_api::__private::item_listens(mod_api::HookId::OnBlockPlacedBy, &stack.item) {
            return;
        }
        // setPlacedBy (for example a jukebox) can change the state again.
        let state = self.world.block(pos.x, pos.y, pos.z);
        let face = match ctx.face {
            Direction::Down => mod_api::BlockFace::Down,
            Direction::Up => mod_api::BlockFace::Up,
            Direction::North => mod_api::BlockFace::North,
            Direction::South => mod_api::BlockFace::South,
            Direction::West => mod_api::BlockFace::West,
            Direction::East => mod_api::BlockFace::East,
        };
        self.native_on_block_placed_by(super::fire::OnBlockPlacedByCall {
            stack,
            placer,
            pos: [pos.x, pos.y, pos.z],
            state,
            face,
            click: [ctx.hit.x, ctx.hit.y, ctx.hit.z],
        });
    }
}
