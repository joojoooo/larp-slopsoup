//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    /// Converts console sampler fields into a sanitized D3D12 descriptor.
    ///
    /// `aniso_point_mip`: whether the host supports anisotropic filtering
    /// with point mips ([`aniso_point_mip`]).
    fn host(&self, aniso_point_mip: bool) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        // CreateSamplerX encodes point sampling as ANISO_POINT on both
        // axes. At 1x this is one point tap. D3D12's anisotropic filter
        // would blend neighbouring texels and force linear mip filtering.
        let point_1x = self.mag == 2 && self.min == 2 && self.anisotropy == 1;
        let aniso = !point_1x && (self.mag >= 2 || self.min >= 2);
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            // Anisotropic with point mips where the host supports it
            // (`D3D12_OPTIONS19::AnisoFilterWithPointMipSupported`); else
            // with linear mips (`0x55`), the nearest legal filter.
            0x54 | u32::from(self.mip == 2 || !aniso_point_mip)
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        let min_lod = finite_lod(self.min_lod, 0.0);
        // Without a mip filter the console clamps sampling to `min_lod`.
        let max_lod = if self.mip == 0 {
            min_lod
        } else {
            finite_lod(self.max_lod, min_lod).max(min_lod)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: address_mode(self.address[0]),
            AddressV: address_mode(self.address[1]),
            AddressW: address_mode(self.address[2]),
            MipLODBias: if self.bias.is_nan() {
                0.0
            } else {
                self.bias
                    .clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
            },
            MaxAnisotropy: if aniso {
                self.anisotropy.clamp(1, 16)
            } else {
                1
            },
            ComparisonFunc: if reduction == 1 {
                comparison_func(self.compare)
            } else {
                D3D12_COMPARISON_FUNC_NEVER
            },
            BorderColor: self.border.map(border_component),
            MinLOD: min_lod,
            MaxLOD: max_lod,
        }
    }
}

/// The host's level bias for the console description's two, its LOD bias
/// (word 11) and its secondary LOD bias (word 12): their sum, within what
/// the host takes.
///
/// The console's sampler has both: `LOD_BIAS` (bits 0-13 of word 2, signed
/// 5.8) and `LOD_BIAS_SEC` (bits 14-19, signed 1.4), each added to the
/// computed level. The second holds no more than -2 to 1.9375, so a larger
/// one stops there as the hardware's field does. A word that is no number
/// is no bias.
///
/// The second is where the title puts the bias of its upscaler. When that
/// bias changes (`log2` of the render size over the output's, less one:
/// -1.58 at the console's own two thirds, -2 at half), the title makes its
/// samplers again, those it marks for the bias with the value in this word
/// and nothing in the first (read in its code: +0x12B96B0 stores its one
/// bias at +0x30 of the description). Left out, every texture is sampled
/// as the render size would sample it, not the output's, and the upscaler
/// has a level or two less to work with.
fn level_bias(first: f32, second: f32) -> f32 {
    /// `LOD_BIAS_SEC`'s range: six bits, four of them fraction.
    const SECOND: (f32, f32) = (-2.0, 31.0 / 16.0);
    let number = |v: f32| if v.is_finite() { v } else { 0.0 };
    let sum = number(first) + number(second).clamp(SECOND.0, SECOND.1);
    sum.clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
}

/// Queries `device` directly for `D3D12_OPTIONS19::AnisoFilterWithPointMipSupported`.
/// Older runtimes may reject `D3D12_FEATURE_D3D12_OPTIONS19`, which means no.
fn query_aniso_point_mip(device: &ID3D12Device) -> bool {
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS19::default();
    // SAFETY: `device` is a live shared `ID3D12Device` COM reference upheld by
    // the caller, `options` is an initialized stack-local
    // `D3D12_FEATURE_DATA_D3D12_OPTIONS19` exclusively owned here, and the
    // `D3D12_FEATURE_D3D12_OPTIONS19` query matches its exact type and byte
    // size. Older runtimes may fail the query, which maps to unsupported.
    unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS19,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        )
    }
    .is_ok()
        && options.AnisoFilterWithPointMipSupported.as_bool()
}

/// Whether `device` filters anisotropically with point mips
/// (`D3D12_OPTIONS19`, optional): queried once for the host device. Older
/// runtimes do not know the query, which means no.
pub(crate) fn aniso_point_mip(device: &ID3D12Device) -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| query_aniso_point_mip(device))
}

/// Maps a console address mode (`1..=5`) to host D3D12, falling back to `CLAMP`.
fn address_mode(mode: u32) -> D3D12_TEXTURE_ADDRESS_MODE {
    match mode {
        1..=5 => D3D12_TEXTURE_ADDRESS_MODE(mode as i32),
        _ => D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
    }
}

/// Maps a console comparison function (`1..=8`) to host D3D12, falling back to `NEVER`.
fn comparison_func(func: u32) -> D3D12_COMPARISON_FUNC {
    match func {
        1..=8 => D3D12_COMPARISON_FUNC(func as i32),
        _ => D3D12_COMPARISON_FUNC_NEVER,
    }
}

/// Sanitizes an LOD bound for D3D12, substituting `fallback` for `NaN` and clamping infinities.
fn finite_lod(value: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(-D3D12_FLOAT32_MAX, D3D12_FLOAT32_MAX)
    }
}

/// Sanitizes a border color component for D3D12, replacing `NaN` with `0.0` and clamping to `[0.0, 1.0]`.
fn border_component(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(
            D3D12_MIN_BORDER_COLOR_COMPONENT,
            D3D12_MAX_BORDER_COLOR_COMPONENT,
        )
    }
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
///
/// `aniso_point_mip`: as [`aniso_point_mip`] reports.
pub(crate) fn console(words: &[u32; 27], aniso_point_mip: bool) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: level_bias(f(11), f(12)),
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host(aniso_point_mip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare_d3d12_device() -> Option<ID3D12Device> {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIFactory4,
        };

        let mut device: Option<ID3D12Device> = None;
        if unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.is_ok()
            && let Some(device) = device
        {
            return Some(device);
        }
        let mut warp: Option<ID3D12Device> = None;
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
            let adapter: IDXGIAdapter1 = factory.EnumWarpAdapter().ok()?;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut warp).ok()?;
        }
        warp
    }

    /// A console description with these two bias words and nothing else.
    fn described(first: f32, second: f32) -> [u32; 27] {
        let mut words = [0u32; 27];
        words[11] = first.to_bits();
        words[12] = second.to_bits();
        words
    }

    fn point_1x() -> [u32; 27] {
        let mut words = [0; 27];
        words[1..5].copy_from_slice(&[2, 2, 1, 1]);
        words[6..9].fill(1);
        words[10] = 12.0_f32.to_bits();
        words[13] = 1;
        words[16] = 1;
        words
    }

    #[test]
    fn the_secondary_bias_reaches_the_host_sampler() {
        assert_eq!(console(&described(0.0, -2.0), true).MipLODBias, -2.0);
        assert_eq!(console(&described(0.0, -1.585), true).MipLODBias, -1.585);
        assert_eq!(console(&described(0.0, 0.0), true).MipLODBias, 0.0);
        assert_eq!(console(&described(0.5, 0.0), true).MipLODBias, 0.5);
        assert_eq!(console(&described(0.5, -1.5), true).MipLODBias, -1.0);
    }

    #[test]
    fn a_bias_stays_within_what_the_hardware_and_the_host_take() {
        assert_eq!(level_bias(0.0, -2.585), -2.0);
        assert_eq!(level_bias(0.0, 3.0), 1.9375);
        assert_eq!(level_bias(-15.0, -2.0), -16.0);
        assert_eq!(level_bias(15.0, 1.0), 15.99);
        assert_eq!(level_bias(f32::NAN, -2.0), -2.0);
        assert_eq!(level_bias(0.5, f32::INFINITY), 0.5);
    }

    #[test]
    fn one_tap_point_preserves_the_requested_mip_filter() {
        let mut words = point_1x();
        let desc = console(&words, true);
        assert_eq!(desc.Filter, D3D12_FILTER_MIN_MAG_MIP_POINT);
        assert_eq!((desc.MinLOD, desc.MaxLOD, desc.MaxAnisotropy), (0.0, 12.0, 1));
        words[3] = 2;
        assert_eq!(
            console(&words, true).Filter,
            D3D12_FILTER_MIN_MAG_POINT_MIP_LINEAR
        );
    }

    #[test]
    fn one_tap_point_keeps_comparison_and_reduction() {
        let mut words = point_1x();
        words[16] = D3D12_COMPARISON_FUNC_LESS_EQUAL.0 as u32;
        assert_eq!(
            console(&words, true).Filter,
            D3D12_FILTER_COMPARISON_MIN_MAG_MIP_POINT
        );
        words[5] = 1;
        assert_eq!(
            console(&words, true).Filter,
            D3D12_FILTER_MINIMUM_MIN_MAG_MIP_POINT
        );
        words[5] = 2;
        assert_eq!(
            console(&words, true).Filter,
            D3D12_FILTER_MAXIMUM_MIN_MAG_MIP_POINT
        );
    }

    #[test]
    fn anisotropic_linear_and_multiple_taps_keep_anisotropy() {
        for (xy, ratio) in [(3, 1), (3, 4), (3, 16), (2, 4)] {
            let mut words = point_1x();
            words[1..3].fill(xy);
            words[3] = 2;
            words[13] = ratio;
            let desc = console(&words, true);
            assert_eq!(desc.Filter, D3D12_FILTER_ANISOTROPIC);
            assert_eq!(desc.MaxAnisotropy, ratio);
        }
    }

    #[test]
    fn anisotropic_samplers_keep_point_mips_where_the_host_can() {
        let mut w = [0u32; 27];
        w[1] = 3;
        w[2] = 3;
        w[13] = 8;
        for (mip, supported, filter) in [
            (1, true, 0x54),
            (1, false, 0x55),
            (2, true, 0x55),
            (2, false, 0x55),
            (0, true, 0x54),
            (0, false, 0x55),
        ] {
            w[3] = mip;
            let d = console(&w, supported);
            assert_eq!(d.Filter.0, filter, "mip filter {mip}, point-mip support {supported}");
            assert_eq!(d.MaxAnisotropy, 8);
        }
        w[3] = 1;
        w[16] = 4;
        assert_eq!(console(&w, true).Filter.0, 0xd4);
        assert_eq!(console(&w, false).Filter.0, 0xd5);
        w[16] = 0;
        w[5] = 2;
        assert_eq!(console(&w, true).Filter.0, 0x1d4);
        assert_eq!(console(&w, false).Filter.0, 0x1d5);
        w[5] = 1;
        assert_eq!(console(&w, true).Filter.0, 0x154);
        assert_eq!(console(&w, false).Filter.0, 0x155);
    }

    #[test]
    fn sanitized_fields_reject_invalid_modes_and_nan_bounds() {
        let mut w = [0u32; 27];
        w[6..9].copy_from_slice(&[0, 6, 99]);
        w[9] = f32::NAN.to_bits();
        w[10] = f32::NEG_INFINITY.to_bits();
        w[11] = f32::NAN.to_bits();
        w[16] = u32::MAX;
        w[17..21].copy_from_slice(&[
            f32::NAN.to_bits(),
            f32::NEG_INFINITY.to_bits(),
            f32::INFINITY.to_bits(),
            2.5_f32.to_bits(),
        ]);
        w[3] = 2;
        let d = console(&w, true);
        assert_eq!([d.AddressU, d.AddressV, d.AddressW], [D3D12_TEXTURE_ADDRESS_MODE_CLAMP; 3]);
        assert_eq!(d.ComparisonFunc, D3D12_COMPARISON_FUNC_NEVER);
        assert_eq!(d.BorderColor, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(d.MinLOD, 0.0);
        assert_eq!(d.MaxLOD, 0.0);
        assert_eq!(d.MipLODBias, 0.0);
    }

    #[test]
    fn the_host_takes_its_anisotropic_samplers() {
        let Some(device) = bare_d3d12_device() else {
            return;
        };
        let supported = query_aniso_point_mip(&device);
        let mut w = [0u32; 27];
        (w[1], w[2], w[3], w[13]) = (3, 3, 1, 16);
        let point_mip = console(&w, supported);
        assert_eq!(point_mip.Filter.0, if supported { 0x54 } else { 0x55 });
        w[3] = 2;
        let linear_mip = console(&w, supported);
        assert_eq!(linear_mip.Filter.0, 0x55);
        let heap_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        unsafe {
            let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&heap_desc).expect("heap");
            let slot = heap.GetCPUDescriptorHandleForHeapStart();
            device.CreateSampler(&point_mip, slot);
            device.CreateSampler(&linear_mip, slot);
            assert!(device.GetDeviceRemovedReason().is_ok());
        }
    }
}
