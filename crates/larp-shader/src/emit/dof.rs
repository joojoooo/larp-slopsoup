//! Depth-of-field shader edits from Darner (theforgotten669, 4da8932) and
//! DropItLikeItsHot (48e671e), GPL-3.0-or-later.

use std::sync::OnceLock;

use crate::gfx10;
use crate::native::{HwStage, NativeProgram};

static DEPTH_OF_FIELD: OnceLock<bool> = OnceLock::new();

/// Sets the startup choice before any game shaders are translated. Defaults to off.
pub fn set_depth_of_field(enabled: bool) {
    let _ = DEPTH_OF_FIELD.set(enabled);
}

/// Entry names of the passes where the donor's circle-of-confusion clamp can occur.
/// The main scene composite shares a name with the effect's composite but has a different suffix.
const SHADERS: &[&[u8]] = &[
    b"CS_Composite_19260497_Wrapped",
    b"CS_DOF2TileClassificationDownsample8x8_3a39267b_Wrapped",
    b"CS_SceneColorTemporalResolveDOFAware_ecd3fb1f_Wrapped",
    b"CS_SceneColorTemporalResolveDualOutputDOFAware_ecd3fb1f_Wrapped",
    b"CS_SceneColorTemporalResolveDualOutputWithLumaDOFAware_ecd3fb1f_Wrapped",
    b"CS_SceneColorTemporalResolveWithLumaDOFAware_ecd3fb1f_Wrapped",
    b"CS_TileClassificationDownsample8x8_3a39267b_Wrapped",
    b"PS_ClassificationTileDownsampleHorizontal_1ee0b30c_Wrapped",
    b"PS_ClassificationTileDownsampleVertical_48d51892_Wrapped",
    b"PS_Composite_1c84c9be_Wrapped",
    b"PS_CompositeIndirectDrawBlend_b2bfd10d_Wrapped",
    b"PS_CopyColorAndCoC_c03c8b08_Wrapped",
    b"PS_DownsampleColorAndCoC_2b2010b8_Wrapped",
];

fn is_dof_shader(container: &[u8]) -> bool {
    const END: &[u8] = b"_Wrapped";
    let identifier = |&b: &u8| b.is_ascii_alphanumeric() || b == b'_';
    container.windows(END.len()).enumerate().any(|(offset, word)| {
        let end = offset + END.len();
        if word != END || container.get(end).is_some_and(identifier) {
            return false;
        }
        let start = container[..offset].iter().rposition(|b| !identifier(b)).map_or(0, |i| i + 1);
        SHADERS.contains(&&container[start..end])
    })
}

pub(super) fn patches_for(container: &[u8], program: &NativeProgram) -> Vec<(usize, u32)> {
    if DEPTH_OF_FIELD.get() == Some(&true)
        || !matches!(program.stage, HwStage::Ps | HwStage::Cs)
        || container.len() > 16_384
        || !is_dof_shader(container)
    {
        return Vec::new();
    }
    clamp_patches(&program.code)
}

/// Sets the circle of confusion to zero where the shader clamps it to 23 pixels.
/// The replacement preserves the three dwords and destination of each matching instruction.
fn clamp_patches(code: &[u8]) -> Vec<(usize, u32)> {
    const MAX: u32 = 23.0_f32.to_bits();
    const MIN: u32 = (-23.0_f32).to_bits();
    const LITERAL: u32 = 0xff;
    const ZERO: u32 = 0x80;
    const NOP: u32 = 0xbf80_0000;

    let Ok(instructions) = gfx10::decode(code) else {
        return Vec::new();
    };
    let mut lower_bounds = [false; 128];
    let mut patches = Vec::new();
    for instruction in &instructions {
        match *instruction.words.as_slice() {
            // s_mov_b32 s<d>, -23.0
            [word, MIN] if word & 0xff80_ffff == 0xbe80_03ff => {
                lower_bounds[((word >> 16) & 0x7f) as usize] = true;
            }
            // v_med3_f32 v<d>, value, lower bound, 23.0, with no modifiers.
            [first, second, MAX] if first >> 8 == 0x00d5_5700 && second >> 27 == 0 => {
                let low = ((second >> 9) & 0x1ff) as usize;
                let high = (second >> 18) & 0x1ff;
                if high == LITERAL && (low == ZERO as usize || lower_bounds.get(low) == Some(&true)) {
                    let mov = 0x7e00_0200 | ((first & 0xff) << 17) | ZERO;
                    let at = instruction.offset;
                    patches.extend([(at, mov), (at + 4, NOP), (at + 8, NOP)]);
                }
            }
            _ => {}
        }
    }
    patches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_effects_own_composite_matches() {
        assert!(is_dof_shader(b"\0PS_Composite_1c84c9be_Wrapped\0"));
        assert!(!is_dof_shader(b"\0PS_Composite_97148495_Wrapped\0"));
        assert!(!is_dof_shader(b"\0My_PS_Composite_1c84c9be_Wrapped\0"));
        assert!(!is_dof_shader(b"\0PS_Composite_1c84c9be_WrappedExtra\0"));
    }

    #[test]
    fn rewrites_only_matching_clamps_and_preserves_destinations() {
        let words: [u32; 12] = [
            0xbe88_03ff, 0xc1b8_0000, // s8 = -23
            0xd557_0001, 0x03fc_1102, 0x41b8_0000, // v1, s8
            0xd557_0007, 0x03fd_0107, 0x41b8_0000, // v7, inline zero
            0xd557_0002, 0x03fc_1302, 0x41b8_0000, // v2, s9
            0xbf81_0000,
        ];
        let code: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(
            clamp_patches(&code),
            [(8, 0x7e02_0280), (12, 0xbf80_0000), (16, 0xbf80_0000),
             (20, 0x7e0e_0280), (24, 0xbf80_0000), (28, 0xbf80_0000)]
        );
    }
}
