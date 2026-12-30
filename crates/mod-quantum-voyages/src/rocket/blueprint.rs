//! Flight hardware and envelope. Airframes are discovered in the world.
pub type Pos = [i32; 3];
pub const COMPUTER: &str = "create_quantum:flight_computer";
pub const HATCH: &str = "create_quantum:boarding_hatch";
pub const CHAMBER: &str = "create_quantum:pressure_chamber";
pub const PANEL: &str = "create_quantum:hull_panel";
pub const SLOPE: &str = "create_quantum:rocket_fairing";
pub const BLACK: &str = "create_quantum:heat_shield";
pub const FRAME: &str = "create_quantum:thrust_frame";
pub const GLASS: &str = "create_quantum:cabin_glass";
pub const JOINT: &str = "create_quantum:booster_clamp";
pub const RADIUS: i32 = 7;
pub const ORBIT: &str = "create_quantum:orbit";
pub const DOCK: Pos = [8, 64, 8];
pub const PARK: Pos = [8, 128, 8];
pub const BERTH: Pos = [8, 64, -24];
pub const CLIMB: i32 = 44;
pub const DESCENT: i32 = 28;
pub const START_DELAY: u16 = 160;

pub fn structural(id: &str) -> bool {
    matches!(
        id,
        PANEL | SLOPE | BLACK | FRAME | GLASS | JOINT | CHAMBER | COMPUTER | HATCH
    )
}

pub fn at(pad: Pos, local: Pos) -> Pos {
    [0, 1, 2].map(|i| pad[i] + local[i])
}

pub fn base(pos: Pos, offset: Pos) -> Pos {
    [0, 1, 2].map(|i| pos[i] - offset[i])
}
