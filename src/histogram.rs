//! 亮度直方图，以及把"输入亮度"映射到"扩展后亮度轴"的那套坐标。
//!
//! # 为什么轴要分两段
//!
//! SDR 直方图只讲 0..1 之间的事。可这张图实际会被提亮：`knee` 以上的部分按
//! 曲线抬起，最高到 `max_boost` 倍。如果还按 0..1 画，那部分就被挤成右边一
//! 根柱子，看不出"哪些亮度被抬、抬了多少"。
//!
//! 所以横轴拆成两段：
//!
//! - 左边 `0..SDR_SHARE` 是 SDR 区，按感知亮度（sRGB 编码值）等距展开，和普通
//!   直方图一模一样；
//! - 右边 `SDR_SHARE..1` 是 HDR 区，按 **log2 倍率** 均匀展开——`log2` 才是
//!   亮度的感知刻度，1× 到 2× 与 2× 到 4× 占一样宽。
//!
//! HDR 段用固定刻度，从 1× 到 [`HDR_MAX`]× 铺满，和当前参数无关。这样轴不会
//! 在拖动时自己缩放：`max_boost` 就是 HDR 段里一根可以左右拖的竖线，`knee`
//! 是 SDR 段里另一根，两根线都落在固定的刻度上，拖起来不会打架。
//!
//! 每个输入亮度先按曲线算出它会被抬到多少（相对 SDR 白点的线性倍率），再落到
//! 轴上：倍率 ≤ 1 的进 SDR 段，> 1 的进 HDR 段。于是"曲线把高光摊开"这件事
//! 在图上就是看得见的形状，`knee` 决定从哪儿开始摊，`max_boost` 决定摊到哪儿。
//!
//! 这个模块只有数据和算术，不碰 egui——它在 Android 端也要编译。画图那部分在
//! `editor::histogram_panel`。

use ultrahdr_core::color::{srgb_eotf, srgb_oetf};

use crate::ToneParams;

/// SDR 段占横轴的比例。剩下的给 HDR 段。
pub const SDR_SHARE: f32 = 0.74;

/// HDR 段右端对应的倍率。轴上永远铺到这么大，与当前 `max_boost` 无关。
pub const HDR_MAX: f32 = 8.0;

/// 直方图 bin 数。
pub const BINS: usize = 256;

/// 一张图的感知亮度分布。
#[derive(Clone)]
pub struct Histogram {
    bins: [u32; BINS],
    total: u32,
}

impl Default for Histogram {
    fn default() -> Self {
        Self {
            bins: [0; BINS],
            total: 0,
        }
    }
}

impl Histogram {
    /// 从一串感知亮度（0..1）统计，落到 256 个 bin。
    pub fn from_levels(levels: &[f32]) -> Self {
        let mut bins = [0u32; BINS];
        for &level in levels {
            let bin = (level.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize;
            bins[bin.min(BINS - 1)] += 1;
        }
        let total = bins.iter().sum();
        Self { bins, total }
    }

    pub fn bins(&self) -> &[u32; BINS] {
        &self.bins
    }

    pub fn total(&self) -> u32 {
        self.total
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// 最高的一个 bin 的计数，用来把纵轴归一化。
    pub fn peak(&self) -> u32 {
        self.bins.iter().copied().max().unwrap_or(0)
    }

    /// 落在 `lo..=hi`（感知亮度）区间里的像素占比。
    pub fn share(&self, lo: f32, hi: f32) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        let lo = (lo.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize;
        let hi = (hi.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize;
        let count: u32 = self.bins[lo.min(hi)..=hi.max(lo)].iter().sum();
        count as f32 / self.total as f32
    }
}

/// 全局曲线在某亮度上给出的倍率，和 `build_gain_map` 里那条公式逐字一致。
pub fn curve_gain(level: f32, tone: ToneParams) -> f32 {
    let max_boost = tone.max_boost.clamp(1.0, 16.0);
    let knee = tone.knee.clamp(0.0, 0.999);
    let span = (1.0 - knee).max(1e-6);
    let t = ((level - knee) / span).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    1.0 + (max_boost - 1.0) * t
}

/// 某亮度的像素提亮后相对 SDR 白点有多少倍（线性），`1.0` = 正好是白点。
pub fn output_linear(level: f32, tone: ToneParams) -> f32 {
    srgb_eotf(level.clamp(0.0, 1.0)) * curve_gain(level, tone)
}

/// 线性倍率落在轴上的位置，`0..1`。
///
/// `y <= 1` 走 SDR 段（感知等距），`y > 1` 走 HDR 段（log2 等距，固定铺到
/// [`HDR_MAX`]）。这里不需要 `tone`——轴本身不随参数变形，变的是图上的形状。
pub fn axis_of_linear(y: f32) -> f32 {
    let y = y.max(0.0);
    if y <= 1.0 {
        // sRGB 编码本身就是感知刻度，直接用。
        return srgb_oetf(y.clamp(0.0, 1.0)) * SDR_SHARE;
    }
    let t = (y.log2() / HDR_MAX.log2()).clamp(0.0, 1.0);
    SDR_SHARE + t * (1.0 - SDR_SHARE)
}

/// [`axis_of_linear`] 的反函数。
pub fn linear_of_axis(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= SDR_SHARE {
        return srgb_eotf((x / SDR_SHARE).clamp(0.0, 1.0));
    }
    let t = (x - SDR_SHARE) / (1.0 - SDR_SHARE);
    2.0f32.powf(t * HDR_MAX.log2())
}

/// 输入亮度在轴上的位置（算上曲线把它抬高了多少）。
pub fn axis_of_level(level: f32, tone: ToneParams) -> f32 {
    axis_of_linear(output_linear(level, tone))
}

/// 轴上 `x` 处对应的输入亮度（只对 SDR 段有意义，超出部分夹到 1.0）。
///
/// 拖 `knee` 手柄时用它把鼠标位置换回亮度值。
pub fn level_of_axis(x: f32) -> f32 {
    (x / SDR_SHARE).clamp(0.0, 1.0)
}

/// SDR 白点在轴上的位置：左边是 SDR，右边是超过 1.0 的提亮区间。
pub fn sdr_end() -> f32 {
    SDR_SHARE
}

/// `knee` 在轴上的位置。
///
/// `knee` 以下不提亮，所以它落在 SDR 段里，位置就是感知坐标按 `SDR_SHARE` 缩放。
pub fn knee_position(tone: ToneParams) -> f32 {
    tone.knee.clamp(0.0, 0.999) * SDR_SHARE
}

/// [`knee_position`] 的反函数，用于拖动。
pub fn knee_of_axis(x: f32) -> f32 {
    level_of_axis(x).clamp(0.0, 0.95)
}

/// `max_boost` 手柄的位置：纯白像素被抬到哪儿，它就画在哪儿。
pub fn boost_position(tone: ToneParams) -> f32 {
    axis_of_linear(tone.max_boost.clamp(1.0, 16.0))
}

/// [`boost_position`] 的反函数，用于拖动。
pub fn boost_of_axis(x: f32) -> f32 {
    let t = ((x - SDR_SHARE) / (1.0 - SDR_SHARE)).clamp(0.0, 1.0);
    2.0f32.powf(t * HDR_MAX.log2()).clamp(1.5, 8.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone() -> ToneParams {
        ToneParams {
            knee: 0.55,
            max_boost: 3.0,
            top_level: 1.0,
            top_stops: 3.0f32.log2(),
        }
    }

    /// 构造一条只在一个 bin 上有值的直方图。
    fn spike(level: f32, count: u32) -> Histogram {
        let mut bins = [0u32; BINS];
        let bin = (level.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize;
        bins[bin.min(BINS - 1)] = count;
        Histogram {
            bins,
            total: count,
        }
    }

    #[test]
    fn histogram_counts_every_pixel_at_its_bin() {
        let levels = [0.0, 0.5, 1.0, 1.0];
        let hist = Histogram::from_levels(&levels);
        assert_eq!(hist.total(), 4);
        assert_eq!(hist.bins()[0], 1);
        assert_eq!(hist.bins()[BINS - 1], 2);
    }

    #[test]
    fn histogram_share_matches_its_bins() {
        let hist = spike(0.9, 100);
        // 0.9 附近 10% 的窗口应该把这一根柱子收进来。
        assert!(hist.share(0.85, 0.95) > 0.99);
        assert_eq!(hist.share(0.0, 0.2), 0.0);
    }

    #[test]
    fn curve_leaves_shadows_alone_and_reaches_the_ceiling() {
        let tone = tone();
        assert!((curve_gain(0.0, tone) - 1.0).abs() < 1e-6);
        assert!((curve_gain(0.4, tone) - 1.0).abs() < 1e-6);
        assert!((curve_gain(1.0, tone) - tone.max_boost).abs() < 1e-4);
    }

    #[test]
    fn axis_is_monotone_and_splits_at_white() {
        let tone = tone();
        let mut last = -1.0;
        for step in 0..=1000 {
            let level = step as f32 / 1000.0;
            let x = axis_of_level(level, tone);
            assert!(x >= last - 1e-6, "轴必须单调");
            assert!((0.0..=1.0).contains(&x));
            last = x;
        }
        // 正好白点落在分界处。
        assert!((axis_of_linear(1.0) - SDR_SHARE).abs() < 1e-5);
        // 提亮后的白点落在 HDR 段里。
        assert!(axis_of_linear(tone.max_boost) > SDR_SHARE + 0.05);
    }

    #[test]
    fn axis_of_linear_is_monotone_across_the_boundary() {
        let mut last = -1.0;
        for step in 0..=400 {
            let y = step as f32 * 0.01;
            let x = axis_of_linear(y);
            assert!(x >= last - 1e-6);
            last = x;
        }
        // 反函数能回来。
        for step in 0..=100 {
            let x = step as f32 / 100.0;
            let back = axis_of_linear(linear_of_axis(x));
            assert!((back - x).abs() < 1e-4, "{x} 回到 {back}");
        }
    }

    #[test]
    fn knee_and_boost_handles_round_trip() {
        for knee in [0.0f32, 0.35, 0.55, 0.9] {
            let mut tone = tone();
            tone.knee = knee;
            // 手柄落在 SDR 段，换回亮度就是位置除以 SDR_SHARE。
            let pos = knee_position(tone);
            assert!(pos <= SDR_SHARE + 1e-6);
            let back = knee_of_axis(pos);
            assert!((back - knee).abs() < 1e-5, "knee {knee} 回到 {back}");
        }
        for boost in [1.5f32, 2.0, 3.0, 4.0, 8.0] {
            let mut tone = tone();
            tone.max_boost = boost;
            let pos = boost_position(tone);
            assert!(pos >= SDR_SHARE - 1e-6, "手柄应该落在 HDR 段");
            let back = boost_of_axis(pos);
            assert!((back - boost).abs() < 1e-3, "{boost} 回到 {back}");
        }
    }

    #[test]
    fn a_flat_grey_lands_left_of_the_hdr_zone() {
        let tone = tone();
        // 中灰提亮后仍然在白点以下。
        assert!(axis_of_level(0.5, tone) < SDR_SHARE);
        // 接近白点的像素被抬进 HDR 段。
        assert!(axis_of_level(0.98, tone) > SDR_SHARE);
    }
}
