//! What a body's animation graph has to offer for the hosts of this crate to use it: slots, parameters and targets by these
//! names. A graph without one of them plays without that part.

/// The hands' IK weights (0..1), and how far the trunk helps the arm reach (0..1).
pub mod params {
    pub const HAND_IK_L: &str = "hand_ik_l";
    pub const HAND_IK_R: &str = "hand_ik_r";
    pub const HAND_BODY_L: &str = "hand_body_l";
    pub const HAND_BODY_R: &str = "hand_body_r";
}

/// The hands' IK targets.
pub mod ik {
    pub const HAND_L: &str = "hand_l";
    pub const HAND_R: &str = "hand_r";
}

/// Montage slots: the upper body over what the legs do, and the whole body.
pub mod slots {
    pub const UPPER: &str = "upper";
    pub const FULL: &str = "full";
}
