// The entries of `by_hash::BOUNDED_SCALAR_READS`: data only. Each shader's
// cache key records whether this rule applies.
&[
    // The decoration blur reads weight pairs at computed offsets. It can read
    // beyond its two-pair SRV. A bounded view returns zero there, as on console,
    // and keeps the following constants from saturating the makeup's alpha.
    0xfd67_a8f1_ed9d_bd52, // horizontal
    0x99c7_7b68_6a2d_332c, // vertical
]
