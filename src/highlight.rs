//! 智能高光蒙版：暗通道先验 + 多尺度反差 + 形态学闭运算。
//!
//! 全局曲线（`1 + (max_boost - 1) * smoothstep(knee, 1, level)`）对整幅图一视
//! 同仁，只要亮度过了起点就提亮，于是云层、白墙、浅色皮肤都会跟着一起变亮，
//! 而真正该亮起来的灯泡、金属反光反而被平均掉了。这里换一种做法：先解出一张
//! 连续的 0..1 权重图 `M`，再由调用方把它压进对数增益域，
//!
//! ```text
//! w = (1 - s) + s * M
//! auto_gain = exp2(w * log2(base_gain))
//! ```
//!
//! 于是 `M = 0` 的像素只剩 `s` 比例的提亮，`M = 1` 的像素保持满档。`M` 由四个
//! 互补的证据融合而来：
//!
//! 1. **绝对亮度**：亮度本身就很高（亮云、天空）的像素，即使反差为零也不该漏；
//! 2. **多尺度正向反差**：`level - box_mean(level)` 的小/大半径响应，分别抓细小
//!    高光和大面积亮区边缘；
//! 3. **暗通道先验**：窗口内最小通道的最小值。白墙、雾、亮天空这类"又亮又中性"
//!    的区域暗通道很高，纯反差检测却几乎没响应，这一支专门补它；
//! 4. **饱和灯光**：`max(R,G,B)` 高且局部反差大的像素（霓虹灯、彩色 LED），
//!    暗通道会因为它有一个通道接近 0 而失效，这一支兜住。
//!
//! 四支各自过 `smoothstep` 映射到 `[0,1]`，按"证据 OR"合成，再乘一道亮度门限，
//! 最后做半径 1 的灰度闭运算（先膨胀后腐蚀）填掉蒙版里的针孔、磨平毛刺。
//!
//! 计算始终在长边 [`WORK_EDGE`] 的副本上做：半径 6/24 因此等价于固定的视觉尺度，
//! 一张 12 MP 和一张 50 MP 的照片会得到同样粗细的结果，代价也与原图大小无关。

use rayon::prelude::*;
use ultrahdr_core::color::{luma_coefficients, srgb_eotf, srgb_oetf};
use ultrahdr_core::ColorGamut;

/// 蒙版的计算分辨率（长边像素）。原图再大也只降到这个尺寸，之后按需双线性放大。
pub const WORK_EDGE: u32 = 1024;

/// 小半径：灯泡、金属反光、水面碎光这类细节高光。
const SMALL_RADIUS: usize = 6;
/// 大半径：云边、天窗、逆光轮廓这类大面积亮区的边缘。
const LARGE_RADIUS: usize = 24;
/// 暗通道窗口。比亮度半径大一些，才能稳定地"看穿"一小块彩色区域。
const DARK_RADIUS: usize = 8;

/// `0..1` 线性光亮度 → 感知亮度对照表的格数。
const TABLE: usize = 1024;

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 把一段区间映射成 `0..1`：`lo` 以下为 0，`hi` 以上为 1，中间是平滑过渡。
fn ramp(value: f32, lo: f32, hi: f32) -> f32 {
    smoothstep((value - lo) / (hi - lo).max(1e-6))
}

/// 取 `fraction` 分位的值（0..1）。用于找出蒙版的真实峰值，不要被个别噪点带偏。
fn percentile_of(values: &[f32], fraction: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut histogram = [0u32; 256];
    for &value in values {
        let bin = (value.clamp(0.0, 1.0) * 255.0).round() as usize;
        histogram[bin] += 1;
    }
    let total: u32 = values.len() as u32;
    let want = ((total as f64) * (fraction.clamp(0.0, 1.0) as f64)).ceil() as u32;
    let mut seen = 0u32;
    for (bin, &count) in histogram.iter().enumerate() {
        seen += count;
        if seen >= want {
            return bin as f32 / 255.0;
        }
    }
    1.0
}

fn decode_table() -> [f32; 256] {
    let mut table = [0.0f32; 256];
    for (value, slot) in table.iter_mut().enumerate() {
        *slot = srgb_eotf(value as f32 / 255.0);
    }
    table
}

/// 线性光 → sRGB 编码的查找表，带线性插值。
///
/// 一帧要编码几十万次 `powf`，查表把这一步从微秒级压到纳秒级；`0.001` 的量化
/// 步长远小于 8 bit 源图能表达的精度。
struct EncodeTable {
    values: Vec<f32>,
}

impl EncodeTable {
    fn new() -> Self {
        let values = (0..=TABLE)
            .map(|i| srgb_oetf(i as f32 / TABLE as f32))
            .collect();
        Self { values }
    }

    fn apply(&self, linear: f32) -> f32 {
        let scaled = linear.clamp(0.0, 1.0) * TABLE as f32;
        let index = (scaled as usize).min(TABLE - 1);
        let fraction = scaled - index as f32;
        let a = self.values[index];
        let b = self.values[index + 1];
        a + (b - a) * fraction
    }
}

/// O(N) 矩形最小值滤波，用单调队列实现。
///
/// 分成横、竖两趟：每趟对一行（列）维护一个"值单调递增、下标单调递增"的双端
/// 队列，队首永远是当前窗口的最小值。每个像素进出队各一次，所以总数是线性的，
/// 与窗口半径无关。
///
/// 边缘按"复制边界"处理（窗口越界时用最近的边缘像素），这样图像四周不会凭空
/// 出现一圈暗边。
pub fn min_rect(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    rect_filter(src, width, height, radius, false)
}

/// O(N) 矩形最大值滤波。灰度膨胀用它，`min_rect` 的镜像操作。
pub fn max_rect(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    rect_filter(src, width, height, radius, true)
}

/// 转置：`w × h` 的缓冲变成 `h × w`。
///
/// 纵向的滑动窗口在行优先布局里是跨步访问，写不成单调队列；先转置、再按行跑同
/// 一个 kernel、再转回来，三趟都是线性且可以并行，比在列上做朴素循环稳得多。
fn transpose(src: &[f32], width: usize, height: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; width * height];
    out.par_chunks_mut(height).enumerate().for_each(|(x, row)| {
        for (y, slot) in row.iter_mut().enumerate() {
            *slot = src[y * width + x];
        }
    });
    out
}

/// 对每一行做一次一维单调队列滤波。`width` 是行宽，`height` 是行数。
fn line_rect(src: &[f32], width: usize, height: usize, radius: usize, want_max: bool) -> Vec<f32> {
    let mut out = vec![0.0f32; width * height];
    out.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let base = y * width;
        let window = &src[base..base + width];
        let mut deque: std::collections::VecDeque<usize> =
            std::collections::VecDeque::with_capacity((2 * radius + 1).min(width) + 1);
        let mut next = 0usize;
        for (x, slot) in row.iter_mut().enumerate() {
            let hi = (x + radius).min(width - 1);
            while next <= hi {
                let value = window[next];
                while let Some(&back) = deque.back() {
                    let back_value = window[back];
                    let dominated = if want_max {
                        back_value <= value
                    } else {
                        back_value >= value
                    };
                    if !dominated {
                        break;
                    }
                    deque.pop_back();
                }
                deque.push_back(next);
                next += 1;
            }
            let lo = x.saturating_sub(radius);
            while let Some(&front) = deque.front() {
                if front >= lo {
                    break;
                }
                deque.pop_front();
            }
            // 队列为空是不可能的：`next > hi >= x >= lo`，窗口里至少有一个像素。
            *slot = deque.front().map_or(window[x], |&front| window[front]);
        }
    });
    out
}

fn rect_filter(src: &[f32], width: usize, height: usize, radius: usize, want_max: bool) -> Vec<f32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let horizontal = line_rect(src, width, height, radius, want_max);
    let flipped = transpose(&horizontal, width, height);
    let vertical = line_rect(&flipped, height, width, radius, want_max);
    transpose(&vertical, height, width)
}

/// 对每一行做一次一维前缀和均值。
fn line_mean(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; width * height];
    out.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let base = y * width;
        let mut sums = vec![0.0f32; width + 1];
        for x in 0..width {
            sums[x + 1] = sums[x] + src[base + x];
        }
        for (x, slot) in row.iter_mut().enumerate() {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            *slot = (sums[hi] - sums[lo]) / (hi - lo) as f32;
        }
    });
    out
}

/// O(N) 滑动窗口均值，用前缀和实现。
///
/// 边缘窗口会变窄，除数用的是窗口里实际的像素数而不是 `2r+1`，否则图像四周会
/// 被"虚拟的 0"拉暗，反差检测就会在边框上误报。
pub fn box_mean(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let horizontal = line_mean(src, width, height, radius);
    let flipped = transpose(&horizontal, width, height);
    let vertical = line_mean(&flipped, height, width, radius);
    transpose(&vertical, height, width)
}

/// 一张算好的高光权重图，值域 `0..1`。
///
/// 尺寸是 [`build`](Self::build) 时的计算分辨率，可能小于原图；调用方要按归一化
/// 坐标 [`sample`](Self::sample) 取值，而不是直接拿原图坐标索引。
#[derive(Clone)]
pub struct HighlightMask {
    pub width: u32,
    pub height: u32,
    /// `width * height` 个 `0..1` 权重，行优先。
    pub data: Vec<f32>,
}

impl HighlightMask {
    /// 把一张 RGB8 图变成高光蒙版。
    ///
    /// `rgb` 是行优先、每像素 3 字节的原始画面；返回的蒙版在长边
    /// [`WORK_EDGE`] 的副本上计算，大图会先在线性光里按面积平均降采样。
    pub fn build(rgb: &[u8], width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        if rgb.len() < (width as usize) * (height as usize) * 3 {
            return Self {
                width,
                height,
                data: vec![0.0; (width as usize) * (height as usize)],
            };
        }

        let longest = width.max(height);
        let (work_w, work_h) = if longest <= WORK_EDGE {
            (width, height)
        } else {
            let scale = WORK_EDGE as f32 / longest as f32;
            (
                ((width as f32 * scale).round() as u32).max(1),
                ((height as f32 * scale).round() as u32).max(1),
            )
        };

        let decode = decode_table();
        let encode = EncodeTable::new();

        // ---- 1. 降采样到工作分辨率（线性光下按面积平均）-------------------
        let (work_wu, work_hu) = (work_w as usize, work_h as usize);
        let pixels = work_wu * work_hu;
        let linear = downscale(rgb, width as usize, height as usize, work_wu, work_hu, &decode);

        // ---- 2. 每像素特征：感知亮度 L、最大/最小通道、暗通道输入 ----------
        let luma = luma_coefficients(ColorGamut::Bt709);
        let mut level = vec![0.0f32; pixels];
        let mut vmax = vec![0.0f32; pixels];
        let mut vmin = vec![0.0f32; pixels];
        level
            .par_iter_mut()
            .zip(vmax.par_iter_mut())
            .zip(vmin.par_iter_mut())
            .enumerate()
            .for_each(|(i, ((level, vmax), vmin))| {
                let (r, g, b) = (linear[i * 3], linear[i * 3 + 1], linear[i * 3 + 2]);
                let luminance = luma[0] * r + luma[1] * g + luma[2] * b;
                *level = encode.apply(luminance.clamp(0.0, 1.0));
                *vmax = r.max(g).max(b);
                *vmin = r.min(g).min(b);
            });

        // ---- 3. 四支证据 -------------------------------------------------
        // 绝对亮度：平坦的亮云反差为零，但它确实该亮。
        let absolute: Vec<f32> = level
            .par_iter()
            .map(|&l| ramp(l, 0.62, 0.96) * 0.85)
            .collect();

        // 多尺度反差：`L - box_mean(L)` 只取正响应，负的一半是暗部不是高光。
        //
        // 细尺度在"去噪一级的亮度"上算：单像素的 JPEG 振铃和混凝土麻面同样会
        // 产生 0.01 量级的反差，直接在原始 `level` 上取阈值，蒙版就会长出一层
        // 盐粒。先做一次 r=1 的均值再取反差，5×5 以上的真高光仍然完整保留，
        // 因为均值只削掉它边缘那一圈，中心依旧远超门槛。
        let base = box_mean(&level, work_wu, work_hu, 1);
        let small = box_mean(&base, work_wu, work_hu, SMALL_RADIUS);
        let large = box_mean(&base, work_wu, work_hu, LARGE_RADIUS);
        let contrast: Vec<f32> = (0..pixels)
            .into_par_iter()
            .map(|i| {
                let fine = ramp((base[i] - small[i]).max(0.0), 0.018, 0.100);
                let coarse = ramp((base[i] - large[i]).max(0.0), 0.022, 0.140);
                (fine * 0.92).max(coarse * 0.72)
            })
            .collect();

        // 暗通道先验：窗口内最小的"最暗通道"，再转回感知域比较。
        let dark = min_rect(&vmin, work_wu, work_hu, DARK_RADIUS);
        // 中性度：暗通道对纯色区域没有意义，用饱和度把彩色像素的权重压下去。
        let support: Vec<f32> = (0..pixels)
            .into_par_iter()
            .map(|i| {
                let dark_level = encode.apply(dark[i].clamp(0.0, 1.0));
                let saturation = ((vmax[i] - vmin[i]) / vmax[i].max(1e-4)).clamp(0.0, 1.0);
                let neutral = 1.0 - ramp(saturation, 0.12, 0.55);
                ramp(dark_level, 0.52, 0.90) * neutral * 0.80
            })
            .collect();

        // 饱和灯光：`V` 高且局部有反差，暗通道失灵的彩色高光由这一支兜住。
        let glow: Vec<f32> = (0..pixels)
            .into_par_iter()
            .map(|i| {
                let bright = encode.apply(vmax[i].clamp(0.0, 1.0));
                let fine = ramp((level[i] - small[i]).max(0.0), 0.008, 0.070);
                ramp(bright, 0.68, 0.97) * fine * 0.78
            })
            .collect();

        // ---- 4. 融合 -----------------------------------------------------
        // "证据 OR"：任何一支足够强，蒙版就抬起来；但每支都留了折扣系数，
        // 单支独大时不会直接顶到 1，避免出现硬边。
        let mut weight: Vec<f32> = (0..pixels)
            .into_par_iter()
            .map(|i| {
                let keep = (1.0 - absolute[i])
                    * (1.0 - contrast[i])
                    * (1.0 - support[i])
                    * (1.0 - glow[i]);
                1.0 - keep
            })
            .collect();

        // 亮度门限：向暗部扩散是蒙版最典型的翻车方式——高光边缘一圈灰边。
        // 门限压两次：融合前一次，形态学之后再夹一次。
        weight.par_iter_mut()
            .zip(level.par_iter())
            .for_each(|(weight, &level)| {
                *weight *= ramp(level, 0.40, 0.62);
            });

        // ---- 5. 形态学收边 ------------------------------------------------
        // 灰度闭运算 = 先膨胀（取局部最大）再腐蚀（取局部最小）：填补针孔、
        // 连上细缝，同时保持外轮廓不变——开运算会把小高光抹掉，这里不能用。
        let dilated = max_rect(&weight, work_wu, work_hu, 1);
        let closed = min_rect(&dilated, work_wu, work_hu, 1);

        // 闭运算会把权重往暗部推一格，所以再乘一次门限（这次放宽一点，
        // 免得把刚填好的边缘又咬掉），最后做两遍盒式模糊去掉阶梯和残余盐粒。
        let refined: Vec<f32> = closed
            .par_iter()
            .zip(level.par_iter())
            .map(|(&value, &level)| (value * ramp(level, 0.34, 0.56)).clamp(0.0, 1.0))
            .collect();
        // 两遍：r=1 去像素级抖动，r=3 把相邻的碎点连成一片。蒙版只是权重，
        // 不需要保边——真正的边由下面乘回去的亮度门限保住。
        let fine = box_mean(&refined, work_wu, work_hu, 1);
        let smooth = box_mean(&fine, work_wu, work_hu, 3);
        let mut out = refined;
        out.par_iter_mut()
            .zip(fine.par_iter())
            .zip(smooth.par_iter())
            .for_each(|((slot, &fine), &smooth)| {
                *slot = (smooth * 0.70 + fine * 0.30).clamp(0.0, 1.0);
            });

        // ---- 6. 峰值归一 ------------------------------------------------
        // 平滑会把最强的那一小块也一起拉低——高光面积小、四周是低权重的邻域，
        // 均值一摊就只剩七八成。蒙版本身没坏，但它决定了提亮的**上限**：融合
        // 时 `w = (1-s) + s*M`，`M` 到不了 1，用户设的 `max_boost` 就永远不可达，
        // 直方图上写的"上限 3×"就成了空话。
        //
        // 只把接近峰值的那一段推到 1（`peak*0.55 .. peak` 之间平滑过渡），
        // 中间调的相对分布原样保留：这不是整体拉高，而是补上被平滑吃掉的顶端。
        let peak = percentile_of(&out, 0.995);
        if peak > 0.2 {
            let floor = peak * 0.55;
            out.par_iter_mut().for_each(|value| {
                let lift = ramp(*value, floor, peak);
                *value = (*value + (1.0 - *value) * lift).clamp(0.0, 1.0);
            });
        }

        Self {
            width: work_w,
            height: work_h,
            data: out,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// 整数坐标取值，越界夹到边缘。
    pub fn at(&self, x: u32, y: u32) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        let x = x.min(self.width.saturating_sub(1)) as usize;
        let y = y.min(self.height.saturating_sub(1)) as usize;
        self.data[y * self.width as usize + x]
    }

    /// 归一化坐标取值（双线性），`u`/`v` 取 `0..1`。
    ///
    /// 增益图的分辨率和蒙版的计算分辨率一般不同（前者是 `scale` 分之一），
    /// 所以调用方一律走这个函数，不要假设两者尺寸一致。
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let x = (u.clamp(0.0, 1.0) * w as f32 - 0.5).max(0.0);
        let y = (v.clamp(0.0, 1.0) * h as f32 - 0.5).max(0.0);
        let x0 = (x as usize).min(w - 1);
        let y0 = (y as usize).min(h - 1);
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let fx = (x - x0 as f32).clamp(0.0, 1.0);
        let fy = (y - y0 as f32).clamp(0.0, 1.0);
        let top = self.data[y0 * w + x0] * (1.0 - fx) + self.data[y0 * w + x1] * fx;
        let bottom = self.data[y1 * w + x0] * (1.0 - fx) + self.data[y1 * w + x1] * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// 按目标尺寸重采样成一整张（行优先），用于叠加显示。
    pub fn resample(&self, width: u32, height: u32) -> Vec<f32> {
        let (width, height) = (width.max(1), height.max(1));
        let mut out = vec![0.0f32; (width as usize) * (height as usize)];
        out.par_chunks_mut(width as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let v = (y as f32 + 0.5) / height as f32;
                for (x, slot) in row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) / width as f32;
                    *slot = self.sample(u, v);
                }
            });
        out
    }

    /// 蒙版平均值，`0..1`。诊断与自检用。
    pub fn mean(&self) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        self.data.iter().map(|&v| v as f64).sum::<f64>() as f32 / self.data.len() as f32
    }

    /// 达到 `threshold` 的像素占比。
    pub fn coverage(&self, threshold: f32) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        let hits = self.data.iter().filter(|&&v| v >= threshold).count();
        hits as f32 / self.data.len() as f32
    }
}

/// 自动蒙版与用户强度，一起交给增益图计算。
///
/// 强度 `s` 是蒙版与"全局曲线"之间的插值系数：`s = 0` 时公式退化成 `base_gain`
/// 本身（也就是关掉自动蒙版），`s = 1` 时完全由蒙版决定。插值必须在对数域里做，
/// 否则 `s = 0.5` 得到的是"一半的倍率"而不是"一半的档位"——后者才符合肉眼对
/// 亮度的感受。
#[derive(Clone, Copy)]
pub struct AutoHighlight<'a> {
    pub mask: &'a HighlightMask,
    /// `0..1`，0 = 关闭，1 = 完全由蒙版决定。
    pub strength: f32,
}

impl AutoHighlight<'_> {
    /// `w = (1 - s) + s * M`，在归一化坐标 `u`/`v` 处取值。
    pub fn weight(&self, u: f32, v: f32) -> f32 {
        let s = self.strength.clamp(0.0, 1.0);
        if s <= 0.0 {
            return 1.0;
        }
        (1.0 - s) + s * self.mask.sample(u, v)
    }

    /// `auto_gain = exp2(w * log2(base_gain))`。
    ///
    /// `w = 1` 时原样返回 `base_gain`（连浮点误差都不引入），这是关闭自动蒙版
    /// 时逐字节回归能对上的前提。
    pub fn apply(&self, u: f32, v: f32, base_gain: f32) -> f32 {
        let s = self.strength.clamp(0.0, 1.0);
        if s <= 0.0 || base_gain <= 1.0 {
            return base_gain;
        }
        let w = (1.0 - s) + s * self.mask.sample(u, v);
        if w >= 1.0 {
            return base_gain;
        }
        (w * base_gain.log2()).exp2()
    }
}

/// 在线性光里按面积平均降采样。
///
/// 直接对 sRGB 字节取平均会让高光偏暗（编码是凹函数，`mean(oetf) != oetf(mean)`），
/// 而蒙版判的正是高光，这一点偏差不能有。两趟分离滤波：先横向压到目标宽度，
/// 再纵向压到目标高度，每个源像素只读一次。
fn downscale(
    rgb: &[u8],
    width: usize,
    height: usize,
    out_w: usize,
    out_h: usize,
    decode: &[f32; 256],
) -> Vec<f32> {
    let mut mid = vec![0.0f32; out_w * height * 3];
    mid.par_chunks_mut(out_w * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let source = &rgb[y * width * 3..(y + 1) * width * 3];
            for ox in 0..out_w {
                let x0 = (ox * width / out_w).min(width - 1);
                let x1 = (((ox + 1) * width) / out_w).max(x0 + 1).min(width);
                let mut acc = [0.0f32; 3];
                for x in x0..x1 {
                    let pixel = &source[x * 3..x * 3 + 3];
                    acc[0] += decode[pixel[0] as usize];
                    acc[1] += decode[pixel[1] as usize];
                    acc[2] += decode[pixel[2] as usize];
                }
                let count = (x1 - x0) as f32;
                row[ox * 3] = acc[0] / count;
                row[ox * 3 + 1] = acc[1] / count;
                row[ox * 3 + 2] = acc[2] / count;
            }
        });

    let mut out = vec![0.0f32; out_w * out_h * 3];
    out.par_chunks_mut(out_w * 3)
        .enumerate()
        .for_each(|(oy, row)| {
            let y0 = (oy * height / out_h).min(height - 1);
            let y1 = (((oy + 1) * height) / out_h).max(y0 + 1).min(height);
            let count = (y1 - y0) as f32;
            for x in 0..out_w * 3 {
                let mut acc = 0.0f32;
                for y in y0..y1 {
                    acc += mid[y * out_w * 3 + x];
                }
                row[x] = acc / count;
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive_min(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut best = f32::INFINITY;
                for yy in y.saturating_sub(r)..=(y + r).min(h - 1) {
                    for xx in x.saturating_sub(r)..=(x + r).min(w - 1) {
                        best = best.min(src[yy * w + xx]);
                    }
                }
                out[y * w + x] = best;
            }
        }
        out
    }

    fn naive_mean(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let lo_y = y.saturating_sub(r);
                let hi_y = (y + r + 1).min(h);
                let lo_x = x.saturating_sub(r);
                let hi_x = (x + r + 1).min(w);
                let mut sum = 0.0f32;
                for yy in lo_y..hi_y {
                    for xx in lo_x..hi_x {
                        sum += src[yy * w + xx];
                    }
                }
                out[y * w + x] = sum / (((hi_y - lo_y) * (hi_x - lo_x)) as f32);
            }
        }
        out
    }

    /// 伪随机数：固定种子，避免引入 rand 依赖。
    fn noise(count: usize, seed: u32) -> Vec<f32> {
        let mut state = seed | 1;
        (0..count)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state % 10_000) as f32 / 10_000.0
            })
            .collect()
    }

    #[test]
    fn min_rect_matches_naive() {
        let (w, h) = (37, 23);
        let src = noise(w * h, 7);
        for radius in [0, 1, 2, 5, 30] {
            let fast = min_rect(&src, w, h, radius);
            let slow = naive_min(&src, w, h, radius);
            for i in 0..w * h {
                assert!(
                    (fast[i] - slow[i]).abs() < 1e-6,
                    "radius {radius} index {i}: {} vs {}",
                    fast[i],
                    slow[i]
                );
            }
        }
    }

    #[test]
    fn max_rect_matches_naive() {
        let (w, h) = (19, 31);
        let src = noise(w * h, 99);
        let negated: Vec<f32> = src.iter().map(|v| -v).collect();
        let slow: Vec<f32> = naive_min(&negated, w, h, 3).iter().map(|v| -v).collect();
        let fast = max_rect(&src, w, h, 3);
        assert_eq!(fast, slow);
    }

    #[test]
    fn box_mean_matches_naive() {
        let (w, h) = (29, 17);
        let src = noise(w * h, 12345);
        for radius in [0, 1, 4, 40] {
            let fast = box_mean(&src, w, h, radius);
            let slow = naive_mean(&src, w, h, radius);
            for i in 0..w * h {
                assert!(
                    (fast[i] - slow[i]).abs() < 1e-4,
                    "radius {radius} index {i}: {} vs {}",
                    fast[i],
                    slow[i]
                );
            }
        }
    }

    #[test]
    fn flat_dark_image_stays_dark() {
        let (w, h) = (64, 48);
        let rgb = vec![8u8; w * h * 3];
        let mask = HighlightMask::build(&rgb, w as u32, h as u32);
        assert!(mask.mean() < 0.02, "mean was {}", mask.mean());
        assert_eq!(mask.coverage(0.5), 0.0);
    }

    #[test]
    fn flat_white_image_lifts() {
        let (w, h) = (64, 48);
        let rgb = vec![255u8; w * h * 3];
        let mask = HighlightMask::build(&rgb, w as u32, h as u32);
        // 整片纯白：绝对亮度与暗通道都拉满，只有亮度门限之外的地方接近 0。
        assert!(mask.mean() > 0.6, "mean was {}", mask.mean());
    }

    #[test]
    fn only_the_bright_patch_is_masked() {
        let (w, h) = (128, 96);
        let mut rgb = vec![30u8; w * h * 3];
        // 右侧一块接近饱和的灰白光斑。
        for y in 20..70 {
            for x in 80..115 {
                let i = (y * w + x) * 3;
                rgb[i] = 250;
                rgb[i + 1] = 248;
                rgb[i + 2] = 244;
            }
        }
        let mask = HighlightMask::build(&rgb, w as u32, h as u32);
        assert!(mask.at(96, 45) > 0.5, "patch was {}", mask.at(96, 45));
        assert!(mask.at(10, 10) < 0.05, "background was {}", mask.at(10, 10));
        assert!(mask.at(96, 90) < 0.2, "below patch was {}", mask.at(96, 90));
    }

    #[test]
    fn values_stay_in_range_and_are_smooth() {
        let (w, h) = (200, 120);
        let mut rgb: Vec<u8> = noise(w * h * 3, 424242)
            .iter()
            .map(|value| (value * 255.0) as u8)
            .collect();
        for (i, value) in rgb.iter_mut().enumerate() {
            // 造一点结构：上半亮、下半暗。
            let y = (i / 3) / w;
            *value = value.saturating_add(if y < h / 2 { 90 } else { 0 });
        }
        let mask = HighlightMask::build(&rgb, w as u32, h as u32);
        assert!(mask.data.iter().all(|&v| (0.0..=1.0).contains(&v)));
        // 闭运算 + 模糊之后不应出现孤立尖峰。
        let mut jump = 0.0f32;
        for y in 1..mask.height as usize - 1 {
            for x in 1..mask.width as usize - 1 {
                let c = mask.data[y * w + x];
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let n = mask.data[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize];
                    jump = jump.max((c - n).abs());
                }
            }
        }
        assert!(jump < 0.75, "max neighbour jump was {jump}");
    }

    #[test]
    fn downsample_averages_in_linear_light() {
        // 纯黑 + 纯白各半：线性平均是 0.5，编码后约 0.735，而不是 0.5。
        let (w, h) = (4, 2);
        let mut rgb = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 2..4 {
                let i = (y * w + x) * 3;
                rgb[i] = 255;
                rgb[i + 1] = 255;
                rgb[i + 2] = 255;
            }
        }
        let decode = decode_table();
        let linear = downscale(&rgb, w, h, 2, 1, &decode);
        assert!((linear[0] - 0.0).abs() < 1e-5);
        assert!((linear[3] - 1.0).abs() < 1e-5);

        let mask = HighlightMask::build(&rgb, w as u32, h as u32);
        assert_eq!((mask.width, mask.height), (w as u32, h as u32));
    }

    #[test]
    fn the_brightest_highlight_reaches_full_strength() {
        // 小面积高光被平滑摊薄之后，蒙版峰值必须仍然接近 1：
        // `w = (1-s) + s*M` 里 `M` 到不了 1，用户设的提亮上限就永远不可达。
        let (w, h) = (256, 192);
        let mut rgb = vec![40u8; w * h * 3];
        for y in 80..104 {
            for x in 100..124 {
                let i = (y * w + x) * 3;
                rgb[i] = 253;
                rgb[i + 1] = 251;
                rgb[i + 2] = 248;
            }
        }
        let mask = HighlightMask::build(&rgb, w as u32, h as u32);
        let peak = mask.data.iter().fold(0.0f32, |a, &b| a.max(b));
        assert!(peak > 0.95, "peak was {peak}");
        // 中间调不该被这轮归一化抬起来。
        assert!(mask.at(20, 20) < 0.15, "background was {}", mask.at(20, 20));
    }

    #[test]
    fn sample_interpolates_and_clamps() {
        let mask = HighlightMask {
            width: 2,
            height: 2,
            data: vec![0.0, 1.0, 1.0, 1.0],
        };
        assert!((mask.sample(0.0, 0.0) - 0.0).abs() < 1e-5);
        assert!((mask.sample(1.0, 1.0) - 1.0).abs() < 1e-5);
        // 正中心四个采样点平均。
        assert!((mask.sample(0.5, 0.5) - 0.75).abs() < 1e-5);
        assert!((mask.sample(-3.0, 9.0) - 1.0).abs() < 1e-5);
    }
}
