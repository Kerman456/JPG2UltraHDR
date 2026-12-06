# 开发流程与踩坑记录

这份文档记录 `jpg2ultrahdr` 从零到 v0.1.7 的完整过程：怎么起步、做过哪些取舍、
以及每一个真正卡住过我的问题。写它的目的是**下一次做类似的图形/编码类 Rust 工具时不必重走一遍**。

阅读建议：

- 想知道整体是怎么一步步长出来的，看 [开发历程一览](#开发历程一览)。
- 想快速上手，看 [第 1 节](#1-从依赖库的源码开始) 和 [第 6 节](#6-坑位清单) 的一级标题。
- 想知道"为什么这么设计"，看 [第 3 节](#3-关键设计决策)。
- 只想抄操作命令，看 [第 7 节](#7-验证手段) 和 [第 8 节](#8-发版流程)。

---

## 开发历程一览

这个项目不是一次性设计出来的，而是七轮迭代叠起来的。每一轮的顺序都是
**先量数据 → 再改代码 → 最后做逐字节回归**，这个顺序本身比任何一条具体经验都重要。

| 阶段 | 目标 | 主要产出 | 关键教训 |
|---|---|---|---|
| 1 | 把 JPEG 变成 Ultra HDR JPEG | `lib.rs` 的 `convert()` + `build_gain_map()` | 读源码而非示例；`ultrajpeg::decode` 有边界扫描 bug |
| 2 | 做成 Windows 桌面程序 | `main.rs`（eframe 0.36 + modern-egui） | 静态 CRT、隐藏控制台、egui 自带截图 |
| 3 | 移植到 Android | `android-app/`（egui-android-framework 0.4） | 与桌面共用内核要靠 `cfg` 隔离依赖 |
| 4 | 自动推断提亮参数 | `auto_tone()` / `tone_from_percentiles()` | 用 Python 先仿真四版规则，钉住结果量再反解 |
| 5 | 局部蒙版（LrC 式） | `mask.rs` + `editor.rs` + `mask_ui.rs` | 层上限不能超过全局；覆盖层与导出要分开判断 |
| 6 | HEIC 输出与兼容性排查 | `heic.rs` + `docs/gpu-acceleration.md` | "标准正确"≠"这个 App 能显示"；先读对方日志 |
| 7 | 智能高光蒙版 + HDR 直方图 | `highlight.rs` + `histogram.rs` + 直方图面板 | 蒙版要归一到满档，否则上限吃不满；把手就是参数，拖着就必须关掉自动 |

各阶段之间穿插的通用动作：

1. **每次改完都跑 `paint_regress`** —— 它的 SHA256 断言是唯一能证明"旧路径逐字节没变"的手段。
2. **每个卡住过一小时的问题都沉淀成一个 `src/bin/` 工具** —— 17 个 bin 就是这么长出来的。
3. **每轮结束都发一个版本**（0.1.0 → 0.1.7），版本号与文档、截图、APK 一起更新，
   避免"代码领先于文档"越积越多。

---

## 1. 从依赖库的源码开始

这个项目最省时间的一步是：**在写任何代码之前，把要用的 crate 的源码读完**。
文档和示例往往落后于实现，README 里的例子甚至可能是几个版本前的 API。

### 1.1 优先读什么

按可信度排序：

1. **`~/.cargo/registry/src/<hash>/<crate>-<ver>/src/` 里的实际代码** —— 唯一权威。
2. **docs.rs** 的签名页 —— 准确，但没有实现细节。
3. 仓库的 `examples/` —— **最后才看**。本项目参考的 ultrajpeg 示例代码是过期的，
   按它写会编译不过。

一个具体例子：`ultrajpeg` 的 `EncodeOptions` 有 `gain_map: Option<GainMapBundle>` 字段，
但只有在读 `src/lib.rs` 里 `encode()` 的分支时才发现
**`encode_ultra_hdr()` 在 `primary.gain_map` 已被预设时会直接报错**，
而 `encode()` 才是接受 bundle 的那个入口。这个区别在任何文档里都没有并列写出来。

### 1.2 用 grep 确认"某个功能到底有没有"

不要相信 feature 列表和枚举值的存在。`UHDR_CODEC_HEIF` 这个枚举常量在 libultrahdr 1.4.0
的头文件里确实存在，但

```bash
grep -rn "UHDR_CODEC_HEIF" libultrahdr/lib/    # 零命中
```

零命中就意味着它只是个保留位。真正的判断依据是**实现里有没有分支**，不是枚举里有没有名字。

同样的手法也用在 heifer 上：想知道它能不能写 XMP，直接

```bash
grep -rn "xmp" heifer-0.5.1/src/encode.rs
```

看到 `if let Some(xmp) = &m.xmp { writer.add_xmp(image, xmp); }` 才知道
**它只是转发调用方给的 XMP，自己完全不生成** —— 这正是后来 v0.1.5 的 HEIC 在
Android 上不显示 HDR 的根因。

### 1.3 版本号要落到 patch 级

`Cargo.toml` 里写 `"0.5"`，实际锁到 `0.5.1` 还是 `0.5.0-rc8` 差别可能很大。
排查问题时先看 `Cargo.lock`：

```bash
Select-String -Path Cargo.lock -Pattern '^name = "(ultrajpeg|heifer|egui)"' -Context 0,1
```

本项目锁定的实际版本（v0.1.7）：

| crate | 版本 | 用途 |
|---|---|---|
| `ultrajpeg` | 0.5.0-rc8 | Ultra HDR JPEG 封装 |
| `ultrahdr-core` | 0.2.0 | 颜色/亮度数学 |
| `zune-jpeg` | 0.5.15 | 解码源 JPEG |
| `mozjpeg-rs` | 0.9.2 | JPEG 编码（经 ultrajpeg 间接引入） |
| `eframe` / `egui` | 0.36.2 | Windows 界面 |
| `modern-egui` | 0.2.3 | 界面风格组件 |
| `rfd` | 0.18.0 | 文件对话框 |
| `heifer` | 0.5.1 | HEIC 输出 |
| `rayon` | 1.12.0 | 增益图并行 |

---

## 2. 工程骨架

### 2.1 单仓库、双目标

```
jpg2ultrahdr/            转换内核 + Windows GUI + 开发工具
  src/lib.rs             内核（两个平台共用）
  src/highlight.rs       智能高光蒙版（纯 rayon，无 CV 依赖）
  src/histogram.rs       亮度直方图数据 + 分段横轴映射
  src/mask.rs            蒙版系统
  src/heic.rs            HEIC 输出（仅桌面）
  src/config.rs          设置持久化
  src/main.rs            Windows GUI
  src/editor.rs          Windows 蒙版编辑器与直方图面板
  src/bin/               17 个自检/诊断工具
  android-app/           Android 工程（独立 crate，path 依赖 ../）
```

关键点：**桌面依赖放进 `[target.'cfg(not(target_os = "android"))'.dependencies]`**。

```toml
[dependencies]
ultrajpeg = "0.5.0-rc8"
ultrahdr-core = "0.2"
rayon = "1"
anyhow = "1"
zune-jpeg = "0.5"
zune-core = "0.5"

[target.'cfg(not(target_os = "android"))'.dependencies]
eframe = { version = "0.36", default-features = false, features = [...] }
modern-egui = "0.2"
rfd = "0.18"
image = { version = "0.25", default-features = false, features = ["jpeg", "png", "bmp"] }
heifer = { version = "0.5", default-features = false, features = ["encoder"] }
```

这样 Android 编译内核时不会去拉 eframe/wgpu/heifer，交叉编译一次就过。
验证方式是**解包 APK 检查 `.so` 里没有 heifer 的字符串**，而不只是"能编过"。

副作用：Android 端要用 `OutputFormat` 这些类型，得给桌面专属的入口加 `cfg` 兜底：

```rust
#[cfg(target_os = "android")]
fn encode_heic(...) -> Result<Vec<u8>> {
    bail!("此版本不支持 HEIC 输出，请改用 JPG")
}
```

### 2.2 静态链接 MSVC 运行库

`.cargo/config.toml`：

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

不加这个，用户机器上缺 `VCRUNTIME140.dll` 就启动失败。加了之后 `dumpbin /dependents`
里只剩系统 DLL。**"绿色单文件程序"这个承诺是靠这一行兑现的。**

### 2.3 隐藏控制台

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
```

验证方式不是"双击试试"，而是 `dumpbin /headers | findstr subsystem` → `subsystem (Windows GUI)`。

---

## 3. 关键设计决策

### 3.1 不用 `ultrajpeg::decode`，自己用 zune-jpeg

**问题**：真实相机 JPEG 解码报

```
codec error: I/O errors Not enough bytes, expected 1 but found 0
```

**根因**：`ultrajpeg` 用 `find_jpeg_boundaries` 把文件切成多个码流，它会把
**EXIF 里内嵌的缩略图误判成第二张图**。实测 `DSC_0227.jpg` 被切成
`[0, 18894]` + `[19080, 17780]`，主图因此被截断。

**做法**：`decode_source()` 直接用 zune-jpeg：

```rust
let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(data));
decoder.decode_headers()?;
let exif = decoder.exif().map(<[u8]>::to_vec);
let icc = decoder.icc_profile().map(<[u8]>::to_vec);
let info = decoder.info().ok_or_else(|| anyhow!("无法读取图像尺寸"))?;
let pixels = decoder.decode()?;
```

**教训**：一个库的"高层 API"在遇到真实世界的文件时经常不如自己拼底层调用可靠。
遇到解码类报错，先怀疑边界扫描，而不是怀疑文件坏了。

### 3.2 增益图自己算，不用 `compute_gain_map`

`ultrajpeg::compute_gain_map` 把 `max_content_boost` 硬编码成 6.0，而我们需要的曲线是

```
level = srgb_oetf(luminance)          // 转到感知轴
t     = smoothstep((level - knee) / (1 - knee))
gain  = 1 + (max_boost - 1) * t
byte  = round(ln(gain) / ln(max_boost) * 255)   // 对数编码
```

自己算才能控制 `knee`、蒙版叠加和自动推断。代价是要自己写 `GainMapMetadata`：

```rust
max_content_boost: [max_boost; 3],
min_content_boost: [1.0; 3],
gamma: [1.0; 3],
offset_sdr: [OFFSET; 3],       // OFFSET = 1.0/64.0
offset_hdr: [OFFSET; 3],
hdr_capacity_min: 1.0,
hdr_capacity_max: max_boost,
use_base_color_space: true,
```

### 3.3 自动提亮：先钉住结果，再反解参数

固定 `knee = 0.55` 对亮场景太低、对暗调太高。实测 17 张样片，P99.9 全部落在 0.90–0.99，
说明"最亮内容"的分布是稳定的，可以当锚点。

前三版规则都失败了，失败方式很值得记：

| 版本 | 做法 | 失败原因 |
|---|---|---|
| v1 | knee 取 P95，boost 由"已有多少高光"决定 | `boost` 与 `t` 互相抵消，P999 处实际增益恒为 2.5，而 boost 数字在 2.5–6.0 乱跳 |
| v2 | 加 `head = 1 - P999` 调节目标 | knee 被推得贴着 P999，`span` 只剩 0.06，实际增益 1.50–3.45 不稳定 |
| v3 | 加"参与度上限" | `@top` 稳定在 2.80 了，但三张图的 boost 撞到上限 6.00 |
| **v4** | **钉住"最亮内容要涨 1.5 档"，反解 knee** | 采用 |

v4 的核心是反过来（`src/lib.rs:240` 的 `tone_from_percentiles`）：

```rust
const AUTO_TARGET_STOPS: f32 = 1.5;   // 最亮内容要涨 +1.5 档
const AUTO_BOOST_MAX: f32 = 4.0;

// need_t()：要让 P999 处达到目标，曲线在该点的 t 至少要多少
fn need_t() -> f32 {
    let target = 2f32.powf(AUTO_TARGET_STOPS);
    ((target - 1.0) / (AUTO_BOOST_MAX - 1.0)).clamp(0.0, 1.0)
}

// reach = smoothstep⁻¹(need_t())：能被上限兜住的最低 knee
let reach = smoothstep_inv(need_t());
let mut knee = p95.min((p999 - reach) / (1.0 - reach));
knee = knee.clamp(AUTO_KNEE_MIN, AUTO_KNEE_MAX);
knee = knee.min((p999 - 0.02).max(AUTO_KNEE_MIN));   // 不越过直方图顶端

let t = smoothstep((p999 - knee) / (1.0 - knee).max(1e-6));
let max_boost = (1.0 + (target - 1.0) / t).clamp(AUTO_BOOST_MIN, AUTO_BOOST_MAX);
```

结果：17 张图的 `@top` 恒为 2.80（设计目标），boost 只在 P999 贴近 P95 时才升到 4.0。

`smoothstep_inv` 用 40 次二分，对这个精度绰绰有余：

```rust
fn smoothstep_inv(y: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if smoothstep(mid) < y { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}
```

**早期退出**是必须的：极暗的图没有高光余量，硬提会在近黑画面上凭空抹出一块亮斑。

```rust
if t <= 1e-4 {
    return ToneParams { knee, max_boost: AUTO_BOOST_MIN, top_level: p999, top_stops: 0.0 };
}
```

注意这里用 `AUTO_BOOST_MIN`（1.5）而不是 1.0 —— 因为 `log_max = ln(1.0) = 0` 会让编码分支
走 else 写 0，而 metadata 里 `hdr_capacity_max = 1.0` 与实际不符。

**教训**：调参算法的第一版几乎总会写成"两个参数互相抵消"。判断标准是
**"结果量"是否稳定**，而不是"参数值是否看起来合理"。仿真时一定要同时打印
`@top`（曲线在锚点的实际效果）和 `boost`（解出来的参数），只看后者会被骗。

### 3.4 HEIC 用 heifer，不用 libultrahdr

用户最初的方案是用 Google libultrahdr 的 `UHDR_CODEC_HEIF`。查完之后三条全部不成立：

1. **`ultrahdr-sys` 0.1.5 vendor 的是 libultrahdr 1.4.0**，其
   `lib/src/ultrahdr_api.cpp:1156` 明写 `else if (media_type != UHDR_CODEC_JPG)` → `UNSUPPORTED_FEATURE`。
   HEIF 要 ≥ 2.0.0。
2. **即便升到 2.0.2 也不行**：`lib/src/ultrahdr_api.cpp:1391` 的 HEIF 分支要求
   `"heif/avif encoding is supported only with raw intents"` —— 只收原始像素，
   **自己算好的增益图进不去**。而本项目所有蒙版都是在增益图上做文章。
3. 本机没有 cmake/ninja/nasm，静态编 patched libheif 不现实。

改用纯 Rust 的 `heifer` 0.5.1（MIT OR Apache-2.0，`cargo tree` 里无 `cc`/`-sys`/`bindgen`）。
它有两条固定限制，必须写进文档：

- **增益图强制半分辨率**：`encode.rs:378` 是 `base.width.div_ceil(2)`，所以 `scale=1` 会被降采样、`scale=4` 会被升采样。
- **不为调用方生成 XMP**（见 6.6）。

从 `(SDR, HDR)` 反推增益图的公式是确定的，所以把 HDR 按 `linear(SDR) × gain` 构造好交过去，
存进去的就是同一张图。实测重建误差 P50 1.06%、平均 1.66%。

### 3.5 蒙版：在 gain 空间 lerp，而不是替换

```
最终增益 = 全局增益 + w · (本层增益 − 全局增益)
```

采用 over 运算合成覆盖度，与"被摸了几次"无关：

```
value    += a * (target - value)
coverage += a * (1 - coverage)
```

坐标一律归一化到 0..1，`radius` 以**图像宽度**为单位 —— 这样画一次对整批生效，
且屏幕上是圆的。实测三个不同分辨率的文件，归一化后的行范围完全一致（0.125..0.774）。

**一条要命的耦合**（这条坑了两次）：增益图是**对数编码**的，刻度由"整幅图的上限"决定：

```
byte = round(ln(gain) / ln(capacity) * 255)
```

而 `MaskStack::capacity(base)` 取的是所有启用层与全局的最大值。于是一旦某个层的
`max_boost` 高于全局，`capacity` 变大、`ln(capacity)` 变大，**整张图每一个字节都变** ——
即使那些像素的 `gain` 一个都没动。实测 89.6% 的行被改写，"只改了画过的地方"这个前提直接失效。

```rust
pub fn capacity(&self, base: ToneParams) -> f32 {
    let mut cap = base.max_boost.clamp(1.0, 16.0);
    for layer in &self.layers {
        if !layer.enabled || layer.follow_base { continue }
        cap = cap.max(layer.max_boost.clamp(1.0, 16.0));
    }
    cap
}
```

这带来两个后果，必须分开处理：

1. **编辑器新建蒙版时不要抬上限**。默认值定为"上限跟全局一致，起点低 0.15"——
   起点更低就足以让它真的多提亮，而 `capacity` 不变、逐字节回归仍然成立。

```rust
layer.follow_base = false;
layer.max_boost = tone.max_boost;                  // 不抬高 capacity
layer.knee = (tone.knee - 0.15).clamp(0.0, 0.9);   // 只降起点
```

2. **但用户手动把某一层调到更高时必须允许**，否则暗图上自动曲线给出 1.5× 的早退值，
   蒙版想提亮 3× 会被硬顶死。所以 `resolve_tone` 里显式承认这件事：

```rust
// Local layers can only reach the ceiling the metadata advertises. A flat,
// dim picture makes the automatic pass hand back an almost empty curve (see
// the early return in `auto_tone`), which would cap a deliberate mask at
// 1.5x. Raise the ceiling when a mask actually asks for more; pixels outside
// the masks keep their own gain, so this does not lift the rest of the frame.
let wanted = settings.masks.capacity(tone);
if wanted > tone.max_boost {
    tone.max_boost = wanted;
    tone.top_stops = tone.max_boost.log2();
}
```

代价是这一次转换不再满足"只动画过的地方"，但那是用户明确要求更高上限的结果，
不是默认行为。**默认值与手动路径要给不同的答案** —— 这条区分是踩了两次才理清的。

### 3.6 预览与全分辨率重算解耦

拖动时只重刷 1080 px 的预览帧，松手才把结果标记为过期。

```rust
// 没有鼠标事件时 egui 不重绘，延后的重算永远不会到期
if let Some(delay) = self.rebuild.remaining() {
    ctx.request_repaint_after(delay.max(Duration::from_millis(16)));
}
```

`service_rebuild()` 做的**不是**算图，而是把 `Status::Done` 改回 `Pending` ——
增益图只有在导出时才按原图重算，所以这里要做的只是让上一轮结果失效。

### 3.7 智能蒙版：在对数增益域里插值

手绘蒙版解决的是"我想改这一块"，但大多数照片用户想说的其实是同一句："把真正亮的东西提亮"。
于是又加了一层自动蒙版 `highlight.rs`，输出连续的 `0..1` 权重 `M`。

**特征只有四条，但必须互补**。单看任何一条都会漏：

- 绝对亮度 → 平坦亮云（反差为零）；
- 多尺度反差 `L − box_mean(L)`（r=6 / r=24）→ 灯泡、金属反光、亮区边缘；
- 暗通道 `min_{y∈窗口} min(R,G,B)` → 白墙、雾、逆光里"又亮又中性"的区域，
  这类地方反差检测几乎没响应；
- 饱和灯光 `max(R,G,B)` 高 + 局部反差 → 霓虹灯、彩色 LED，暗通道会因为某个通道接近 0 而失效。

四支各自 `smoothstep` 后按 `1 − ∏(1 − eᵢ)` 合成，再乘亮度门限、做 r=1 灰度闭运算。

**关键一步：峰值归一**。做完闭运算和两次均值平滑，`M` 的峰值只有 0.7 左右，
而融合公式是 `w = (1 − s) + s·M`——峰值到不了 1，`max_boost` 就永远吃不满。
实测加了蒙版之后 99.9% 分位的提亮从 2.84× **掉到 2.47×**，等于蒙版在削弱高光。
修法只在最高的一小段上做：

```rust
let peak = percentile_of(&out, 0.995);
if peak > 0.2 {
    let floor = peak * 0.55;
    out.par_iter_mut().for_each(|value| {
        let lift = ramp(*value, floor, peak);
        *value = (*value + (1.0 - *value) * lift).clamp(0.0, 1.0);
    });
}
```

只有接近峰值的像素被推到 1.0，中间调分布原样不动。修完 99.9% 回到 2.74×。

**为什么在对数域插值**：

```
w         = (1 − s) + s · M
auto_gain = exp2(w · log2(base_gain))
```

线性域插值 `(1−s)·base + s·(M·base)` 在 `s` 大的一侧变化会突然加速；对数域里
`s` 从 0 扫到 1 时是均匀的"档数"。而且 `s = 0` 时 `w ≡ 1`、`exp2(log2(base)) = base`，
**结果与关掉蒙版逐字节相同**——这条恒等式就是回归测试的锚点，`AutoHighlight::apply`
里也专门写了早退分支来保证它。

**固定在工作分辨率上算**（长边 `WORK_EDGE = 1024`）。半径 6/24 因此是固定的视觉尺度：
12 MP 和 50 MP 的照片得到同样粗细的结果，代价也与原图大小无关。
实测 928×619 → 39.8 ms、1856×1238 → 48.3 ms、2784×1856 → 46.7 ms，
而一次完整转换约 1334 ms，蒙版只占 3%。

**一处曾经误判的地方**：蒙版图上看，平坦的亮混凝土上有细密颗粒，第一反应是"像素盐"。
量了才发现邻域差均值只有 0.0253——那是混凝土自身的麻面纹理，不是噪声。
判断这类问题必须落在数字上，眼睛看灰度图很容易把纹理看成噪点。

### 3.8 直方图：横轴是分段的，把手就是参数

横轴不是均匀亮度，而是两段：

- 左 74% 按 sRGB 编码后的**感知**亮度排布（和 3.3 里那条曲线用同一个域）；
- 右 26% 是 HDR 扩展区，按 `log2` 排布，刻度**固定** 1×–8×。

刻度固定这一点是试出来才定下的。第一版让 HDR 区随当前 `max_boost` 缩放，
结果两个把手互相打架：拖动上限会改变横轴映射，另一个把手跟着乱跑。
改成固定 8× 之后，`max_boost` 只是一条可以左右拖的竖线，映射与它无关。

纵轴取 `sqrt`，否则最高那根柱子会把其余全压平。

另一个必须做的选择：**拖动 = 接管**。把手的位置就是 `knee` / `max_boost` 本身，
如果 `auto_tone` 还开着，下一帧自动规则会重新算出位置、把手被拽回去，
用户会觉得"拖不动"。所以 `drag_started` 时就写 `settings.auto_tone = false`。

绘制上踩了三个坑（都在 6.20 里）：

- 256 个 `rect_filled` 各自抗锯齿 → 柱宽不足 1 px 时边界缝连成摩尔纹竖条；
- 一条闭合凹多边形交给 egui 三角化 → 被裂成扇形（图上是放射状尖刺）；
- 手写 `epaint::Mesh` 逐柱拼两个三角形 → 相邻柱共用顶点，没有内部羽化边，才干净。

---

## 4. 界面层

### 4.1 egui 的版本约束是硬约束

这个项目的界面层被迫在版本上做了妥协，原因值得记下来：

```toml
eframe = { version = "0.36", default-features = false, features = [
    "glow", "default_fonts", "links", "__screenshot",
] }
modern-egui = "0.2"
```

三条约束同时成立：

1. **`eframe` 的默认 feature 会拉 `accesskit`、`wgpu`、`wayland`、`x11`、`web_screen_reader`**，
   Windows 上纯属浪费，必须 `default-features = false` 再挑需要的几个。
2. **组件库互相锁死在特定 egui 版本上**：`modern-egui` 绑 egui 0.36，`yummy-egui` 绑 egui 0.34.3，
   而且两者还互相 bind —— **最多只能用其中一个**。想同时用就必须降级，而降级只能迁就一个。
3. **Android 端用的是 egui 0.35**（框架锁定），所以桌面 0.36 与安卓 0.35 并存，
   跨平台代码只能用两者都有的 API。

eframe 0.36 的 feature 差异也要注意：没有 `clipboard`、没有 `system_fonts`，
截图要显式加 `__screenshot`；`image` crate 要 `png` 才能存截图。

### 4.2 面板顺序决定布局

```
top → bottom → right(settings, 300) → left(files, 330) → CentralPanel(preview)
```

早期把两个 right 面板叠在一起，预览被挤成一条。**egui 的 Panel 是按添加顺序占位的，
后加的只能拿剩余空间**，所以主内容必须最后加。

### 4.3 中文字体要自己装

egui 默认字体没有 CJK，会显示方块。做法是扫系统字体，找到第一个就用（`src/main.rs:71`）：

```rust
const CANDIDATES: [&str; 4] = [
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/simhei.ttf",
    "C:/Windows/Fonts/Deng.ttf",
    "C:/Windows/Fonts/simsun.ttc",
];
for path in CANDIDATES {
    let Ok(bytes) = std::fs::read(path) else { continue };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("cjk".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
    // 两个族都要加，否则等宽文本（比如路径、参数）里仍然是方块
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push("cjk".to_owned());
    }
    ctx.set_fonts(fonts);
    return;
}
```

Android 端对应的是 `/system/fonts/NotoSansCJK*`。

顺带一提：`☀`/`☾` 这类字符即使有 CJK 字体也是 TOFU，最后是手绘的太阳/月亮。

### 4.4 自定义控件容易犯的两个错

**`ProgressBar` 在 0% 时会画出一个小方块**。源码里是
`let min_width = 2.0 * max(corner_radius.sw, corner_radius.nw).at_most(half_height);`
`filled_width = (width * progress).at_least(min_width)` —— 也就是**填充长度有个下限**，
进度为 0 时仍然画这么宽。圆角默认是 `half_height`（胶囊形），于是 0% 看起来是个圆头色块。
自己画一个 `progress_chip` 反而更简单，也能顺便把文字排进去。

**滑块与 ScrollArea 抢手势**。安卓上这个问题特别严重（见 6.4）。

---

## 5. 平台差异

### 5.1 Windows

- 截图：GDI 的 `CopyFromScreen` / `PrintWindow` 对 eframe 的 GL 表面返回**空白**
  （在 RayLink/GameViewer 这类虚拟显示器上尤其如此）。只有 egui 自身的回读有效：
  设 `EFRAME_SCREENSHOT_TO=<png>`，且必须 `Start-Process -Wait` 启动 ——
  在当前 shell 前台跑 exe 不会生成文件。
- 内存：`GlobalMemoryStatusEx` 拿物理内存，用来算并发上限。
- 文件对话框用 `rfd` 0.18：`FileDialog::new().add_filter().pick_files()/pick_folder()/save_file()`。

### 5.2 Android

用 `egui-android-framework` 0.4.0-alpha.4（GameActivity）。

- **`namespace` 必须保持 `com.example.egui_android`**，因为 `saved_state_jni.rs` 里硬编码了
  `Java_com_example_egui_1android_EguiActivity_*`。改包名会 JNI 找不到符号。
- `Component::Message` 只要求 `'static + Send + Clone + Debug`，**没有 `Copy`**。
  但一旦加了带 `Vec`/`String` 的变体就不能再 `derive(Copy)`，要么去掉 `Copy`，要么用"索引 + 动作枚举"。
- 框架的 `repaint_delay` 在空闲时是 `u64::MAX`，于是 `UiNotifier::check()` 永远不跑、
  进度永远停在"转换中… 0/1"。修法是在 `run_ui` 闭包里主动请求：

```rust
ctx.request_repaint_after(if running { 150ms } else { 1000ms });
```

- 框架自带的 egui 补丁要手动应用（`_ref_eaf/patches/egui/`），否则触摸滚动有两个缺陷：
  指针 `old_pos` 在按下时没重置、`scroll_area` 的 `state.vel` 没清零。做法是把补丁版放进
  `android-app/vendor/egui`，再用 `[patch.crates-io]` 指过去。

---

## 6. 坑位清单

每条按**症状 → 根因 → 做法**写。前六条是真正卡住超过一小时的。

**总览**：

| # | 分类 | 一句话 |
|---|---|---|
| 6.1 | 编译期 | `Arc` 里的数据要 `Arc::make_mut`，且借用结果要先存局部变量 |
| 6.2 | 编译期 | `RefCell::borrow()` 的临时 `Ref` 撑不过语句，先 clone |
| 6.3 | 编译期 | egui 0.36 只有 `smooth_scroll_delta`，没有 `raw_scroll_delta` |
| 6.4 | 运行时 | ScrollArea 抢触摸拖动，`response.drag_*()` 永不触发 |
| 6.5 | 运行时 | `has_effect` 与 `has_weight` 不是同一个问题 |
| 6.6 | 运行时 | HEIC 缺 `hdrgm` XMP，且 ColorOS 只扫 JPEG 分段 |
| 6.7–6.10 | 工具链 | heredoc、相对路径、静默跳过编译、clippy 缺失 |
| 6.11–6.12 | 配置 | 新字段要同时改 `render`/`load`；`reset()` 不该清选中项 |
| 6.13–6.14 | 发版 | tag 要先推；zip 不能带顶层目录 |
| 6.15–6.18 | CI / 打包 | artifact path、setup-android、gradlew 换行、`JAVA_HOME` |
| 6.19 | 度量 | 三个容易看错的数字 |
| 6.20 | 界面 | 直方图不要用矩形拼、不要堆色带、`drag_started` 时指针已离开按下点 |

### 6.1 编译期：`Arc` 里的数据不能直接可变借用

```
error[E0596]: cannot borrow data in an `Arc` as mutable
```

`Settings.masks` 是 `Arc<MaskStack>`（因为批处理每个 worker 都 clone 整个 `Settings`）。
所有写操作都必须先 `Arc::make_mut`：

```rust
fn masks_mut(&mut self) -> &mut MaskStack {
    std::sync::Arc::make_mut(&mut self.settings.masks)
}
```

配套的坑：这样写会报借用冲突

```rust
// E0502: cannot borrow *self as mutable because it is also borrowed as immutable
if let Some(layer) = self.editor.borrow_mut().take_pending() {
    self.masks_mut().push(layer);
}
```

**必须先存局部变量**：

```rust
let pending = self.editor.borrow_mut().take_pending();
if let Some(layer) = pending { self.masks_mut().push(layer); }
```

### 6.2 编译期：`RefCell` 借用与临时值

`Component::render(&self)` 只拿得到 `&self`，所以蒙版编辑器的草稿状态放在
`RefCell<MaskUi>` 里。这会带出两类借用错误。

```
error[E0716]: temporary value dropped while borrowed
```

`self.editor.borrow()` 返回的 `Ref` 是临时的，`.iter()` / `.as_ref()` 挂在它上面就活不过语句。
**先把借用结果 clone 成局部变量再用**：

```rust
// 错：borrow() 返回临时 Ref，iter 挂在它上面，整条链活不过语句
masks.layers().iter().chain(self.editor.borrow().active.iter())
// 对：先把草稿 clone 成局部变量
let active = self.editor.borrow().active.clone();
masks.layers().iter().chain(active.as_ref().into_iter())
```

改名草稿的写回同理 —— 不能直接赋值（会在 `ui.input()` 之后仍持有借用），
要拿到 `as_mut()` 再改字段：

```rust
let renaming = self.editor.borrow().rename.clone();   // 先取出
if let Some((index, text)) = renaming {
    let mut draft = text;
    let response = ui.add(egui::TextEdit::singleline(&mut draft));
    if let Some(slot) = self.editor.borrow_mut().rename.as_mut() {
        slot.1 = draft;                                // 再写回
    }
}
```

另一条同源规则：**不要持有 `Ref` 去调会再借一次的代码**。
`preview_card` 里先用 `let Some(layer) = ...cloned()` 再往下走，就是为此。

### 6.3 编译期：egui 0.36 没有 `raw_scroll_delta`

```
error[E0609]: no field `raw_scroll_delta` on type `&InputState`
```

只有 `smooth_scroll_delta`（`raw_scroll_delta` 在 `i.raw` 里）。滚轮调羽化就改用：

```rust
let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
```

### 6.4 运行时：ScrollArea 抢走触摸拖动，蒙版权重恒为 0

**症状**：手机上在画布拖动后，列表计数从 `0 个` 变成 `1 个`，但画面毫无变化。

**根因**：画布在 `ScrollArea` 里，`DragScroll::OnTouch` 是 egui 0.35 的默认值，
手指一落它就认领整条手势 —— `response.drag_started()/dragged()` 再也不触发，
于是 `Linear` 蒙版的 `end` 一直等于 `start`，`weight_at` 里 `length_squared < 1e-6` 直接返回 0。

**做法**：不要依赖 `Response::drag_*()`，改读原始指针状态：

```rust
let (origin, latest, down, delta) = ui.input(|i| (
    i.pointer.press_origin(), i.pointer.latest_pos(),
    i.pointer.primary_down(), i.pointer.delta(),
));
```

同一套思路也用在自绘滑块上。**另外注意**：只 `Sense::click()` 的控件不能用
`response.is_pointer_button_down_on()` —— 移动超过阈值后 `potential_click_id` 会被清，
标志立刻变 false。要自己判断方向并锁定，用 `data_temp` 记住 `DragAxis`。

**抬手的最后一帧也别丢**：指针抬起时已无 `latest_pos`，线性/径向的终点会停在倒数第二次采样处，
快速横划看起来像只点了一下。收尾前要再推一次 `drag_to(point, point)`。

### 6.5 运行时：`has_effect` 与 `has_weight` 是两个问题

**症状**：新建蒙版后覆盖层与原图**逐字节相同**。

**根因**：`PreviewFrame::coverage()` 开头是 `if !masks.has_effect() { return 零 }`，
而 `has_effect()` 的定义包含 `!layer.follow_base` —— 新建蒙版默认跟随全局，
于是整层被跳过。

**做法**：给覆盖层单独一个更宽松的判断：

```rust
/// This is the question the *overlay* asks, and it is deliberately looser
/// than `has_effect`: a freshly drawn mask follows the base curve, so it
/// changes no gain, but the user still needs to see where it landed.
pub fn has_weight(&self) -> bool {
    self.layers.iter().any(|layer| layer.enabled && layer.opacity > 0.0)
}
```

**导出路径仍用 `has_effect()`**，这样空蒙版能走快路径、逐字节回归仍然成立。

**教训**：一个布尔函数被两处调用时，先问"这两处问的是不是同一个问题"。

### 6.6 运行时：HEIC 在 Android 上不显示 HDR

**症状**：同一次转换，JPG 在一加 15T 相册里有 HDR 效果，HEIC 没有。

**取证**（这一步最关键，直接读设备的 logcat）：

```
W/GainmapDecodeHelper: findGainmapOffset. Failed. no jpegSections. path=...hdr.heic
E/ImageHdr: gainmap decode failed!
```

再从相册 APK 里挖出全部失败分支：

```
findGainmapOffset. Failed. no jpegSections.
findGainmapOffset. Failed. no mpfInfo.
findGainmapOffset. Failed. no primaryXmpInfo.
```

**根因**：ColorOS（一加/OPPO/realme）找增益图的链路是
**"扫 JPEG 分段 → 读 MPF → 读主图 XMP"**，`jpegSections` 是硬要求。
HEIC 按定义没有 JPEG 分段，所以直接放弃、回落 SDR。
而且 `heifer` 只写 ISO 21496-1 的 `tmap` item，**完全不生成 XMP** —— 两条路都断了。

**做法**：
1. 补上 Adobe `hdrgm` XMP（数值直接来自 `GainMapMetadata`，避免两处描述漂移）。
2. **接受 ColorOS 的限制**：补 XMP 不会让 ColorOS 显示 HDR（它要 JPEG 分段），
   所以在 UI 与 README 里明确告知，别让用户整批转完才发现。

```rust
fn gain_map_xmp(max_boost: f32) -> String {
    let boost = max_boost.log2();
    format!(r#"<x:xmpmeta ... hdrgm:Version="1.0"
        hdrgm:GainMapMin="0.000000" hdrgm:GainMapMax="{boost:.6}"
        hdrgm:Gamma="1.000000"
        hdrgm:OffsetSDR="0.000000" hdrgm:OffsetHDR="0.000000"
        hdrgm:HDRCapacityMin="0.000000" hdrgm:HDRCapacityMax="{boost:.6}"
        hdrgm:BaseRenditionIsHDR="False"/>"#)
}
```

**offset 为什么是 0 而不是 JPEG 路径的 1/64**：应用公式是
`(p + offset_base) * 2^log - offset_alternate`。写 0 时退化成 `p * 2^log`，与 heifer 的
`hdr = linear(base) * gain` 完全一致；照抄 1/64 会让读 XMP 的播放器把黑位抬起来。

**教训**：
- "标准正确"和"这个 App 能显示"是两件事。先读对方的失败日志，再猜。
- 拿设备自己生成的文件当模板前，先确认它是不是私有格式。这台一加的
  "HEIC HDR" 其实是 **HEIC 基图 + mdat 之外的裸 JPEG 增益图 + 文件尾 `jxrs` JSON 清单**，
  跟 ISO 21496-1 毫无关系。

### 6.7 工具链：PowerShell 没有 heredoc

```powershell
git commit -F - <<'MSG'      # ParserError: 缺少文件规范
```

用工具先把信息写进文件，再 `git commit -F <file>`。

### 6.8 工具链：相对路径会落到错误的目录

一次 `cd` 之后用相对路径写 `Cargo.toml`，结果在**上一级**生成了 0 字节文件，
之后所有 cargo 命令都报：

```
error: failed searching for potential workspace
invalid potential workspace manifest: ...\Cargo.toml
manifest is missing either a [package] or a [workspace]
```

**做法**：pwsh 里所有文件操作一律用绝对路径。`[System.IO.File]::ReadAllText("相对路径")`
同样会因 cwd 不对而失败。

### 6.9 工具链：`cargo build` 报 Finished 但其实没重编

```
Finished `dev` profile [optimized] target(s) in 0.20s
```

文件 mtime 没变时 cargo 不会重编。**判断依据是输出里有没有 `Compiling <crate>`**。
没有就手动更新 mtime：

```powershell
(Get-Item src\lib.rs).LastWriteTime = Get-Date
```

### 6.10 工具链：`cargo clippy` 不可用

```
error: 'cargo-clippy.exe' is not installed for the toolchain
```

用 `cargo build --release --bins` 的警告作为替代。**保持零警告**是值得的 ——
它能抓出真的 bug（比如某个 `let changed = true;` 恒真导致配置永远标记为脏）。

### 6.11 配置：新字段必须同时改 `render()` 和 `load()`

设置用 key=value 文本存，落盘判断是"渲染出来的文本与上次相同就跳过"。
**如果只在 `load()` 里加了分支而没在 `render()` 里写出来**，那么这个字段永远不会落盘 ——
因为文本永远"没变"。

而且手写测试配置时**必须用 `encode()` 的规范小数位**，否则会误判成持久化坏了：

| 形状 | 格式（`src/mask.rs` 的 `encode_shape`） |
|---|---|
| Linear | `L,` + 5 个数：`start.x`、`start.y`、`end.x`、`end.y` 各 5 位小数，`feather` 3 位 |
| Radial | `R,` + 6 个数：`center.x`、`center.y`、`radius.x`、`radius.y` 5 位，`rotation` 4 位，`feather` 3 位 |
| Brush | `B,` 后每笔先是 `0` 或 `1`（是否擦除），再 `radius`(4 位)、`hardness`(3 位)、`flow`(3 位)，然后若干 `u:v`（各 5 位）；笔画之间用 `;` |
| Luminance | `Y,` + `min`、`max`、`softness`，均 3 位 |
| Color | `C,` + `hue`(4 位)、`tolerance`(4 位)、`sat_min`(3 位)、`softness`(3 位) |

我先写过 4 位小数的 Linear feather，`decode` 成功但 `encode` 输出 3 位，
看起来像"这行被吞掉了"，查了很久才发现是自己写错了格式。

### 6.12 配置：`reset()` 不该重置选中项

**症状**：写入 `selected_layer=1`，启动退出后变成 `0`。

**根因**：`load_frame()` 调 `editor.reset()`，而 `reset()` 里有 `self.selected = 0;` ——
换图时把配置读进来的选中层覆盖掉了。蒙版是跨整批的全局栈，换图不该把面板弹回第 0 层。

**做法**：`reset()` 只清纹理和草稿，选中项交给专门的 `clamp_selection()` 处理越界。

### 6.13 发版：tag 必须先存在

```
422 Unprocessable Entity: tag_name is not a valid tag
```

创建 release 时 `tag_name` 指向的 tag 必须已经推到远端。顺序固定为：
`git tag` → `git push <tag>` → POST release。

### 6.14 发版：zip 不能带顶层目录前缀

```powershell
# 第 4 参数 true 会多出 dist/ 前缀，解压后变成 dist/xxx.exe
[System.IO.Compression.ZipFile]::CreateFromDirectory($src, $zip, $level, $false)
```

### 6.15 CI：`upload-artifact` 的 path 相对仓库根

`defaults.run.working-directory: android-app` 对 `upload-artifact` 的 `path` **无效**。
表现是"构建成功但没有产物"。修法是从 `$GITHUB_ENV` 里写全相对仓库根的路径：

```bash
echo "APK=android-app/$OUT" >> "$GITHUB_ENV"
```

### 6.16 CI：`android-actions/setup-android` 已经坏了

```
Warning: Failed to find package 'tools'
sdkmanager ... failed with exit code 1
```

最新 cmdline-tools 已移除 `tools` 包。**不要用这个 action**，ubuntu-latest 自带 SDK。
但 `sdkmanager` 不在 PATH，要自己找：

```bash
SM=$(ls -d "$ANDROID_HOME"/cmdline-tools/*/bin 2>/dev/null | sort -V | tail -1)
export PATH="$SM:$PATH"
```

### 6.17 CI：gradlew 的换行符

`.gitattributes` 里 `* text=auto eol=lf`，但仓库若配置了 `core.autocrlf=true`，
`gradlew` 会被转成 CRLF，Linux CI 上直接报错。除了加规则还要设执行位：

```bash
git update-index --chmod=+x android-app/android/gradlew
```

### 6.18 Android 打包：`apksigner` 需要 `JAVA_HOME`

```
ERROR: JAVA_HOME is not set and no 'java' command could be found in your PATH.
```

`cargo ndk` 同样需要环境变量齐全：

```powershell
$env:ANDROID_HOME="D:\Android"
$env:ANDROID_NDK_HOME="D:\Android\ndk\27.3.13750724"
$env:JAVA_HOME="C:\Program Files\Microsoft\jdk-21.0.13.21-hotspot"
```

### 6.19 性能：三个数字容易看错

- **artifact 的 `size_in_bytes` 是 zip 压缩后大小**（约 5 MB），不是 APK 本身（约 12 MB）。
  别据它判断构建异常 —— 我第一次看到 5 MB 的产物以为自己漏掉了 `.so`。
- **不能用输出体积判断"蒙版有没有生效"** —— JPEG 重压后画过的地方反而可能更小。
  要比的是 `build_gain_map` 返回的内存增益图。
- **相对误差要设下限**。近黑像素差一个码值就是 100% 误差，报"最差 154%"纯属口径问题。
  只统计亮度 ≥ 0.02 的像素，输出 P50/P99/P99.9。

### 6.20 界面：直方图绘制与拖拽的四个坑

**柱状图不要用 256 个矩形拼**。相邻矩形各画一次抗锯齿边缘，柱宽不足 1 像素时
这些半透明边会连成一条条竖缝，视觉上是摩尔纹。改用一条闭合凹多边形又会被
egui 的三角化裂成扇形（图上是放射状尖刺，明显不是数据形状）。
最后的做法是手写 `epaint::Mesh`，每根非空柱两个三角形、相邻柱共用顶点：

```rust
let a = mesh.vertices.len() as u32;   // 先记下标：colored_vertex 返回 ()
mesh.colored_vertex(pos, color);      // 左下
mesh.colored_vertex(pos, color);      // 左上
mesh.colored_vertex(pos, color);      // 右上
mesh.colored_vertex(pos, color);      // 右下
mesh.add_triangle(a, a + 1, a + 2);
mesh.add_triangle(a, a + 2, a + 3);
```

`Mesh::colored_vertex` 的签名是 `(&mut self, pos, color) -> ()`，不返回索引——
想拿索引只能自己读 `vertices.len()`。

**渐变色带不要堆层**。用 32 条不同 alpha 的色带做渐变，在深色主题下能数出色带边界，
接缝处还会叠出更亮的细线。一个四顶点 `Mesh`（两个三角形，顶点色不同）就是真渐变：

```rust
wash.add_triangle(0, 1, 2);
wash.add_triangle(1, 3, 2);
```

**`PathShape::stroke` 是 `PathStroke` 不是 `Stroke`**，直接传 `Stroke::NONE` 编译不过，
要 `.into()`。另外填充路径和描边路径分开画更省事。

**`response.drag_started()` 成立时指针已经离开按下了**。它要等指针移过一段距离
（默认 6 px）才为真，那时 `interact_pointer_pos()` 已经偏出把手十几像素，
用它挑"离哪个把手近"经常一个都选不中。要用按下位置：

```rust
let origin = ui.input(|i| i.pointer.press_origin())
    .or_else(|| response.interact_pointer_pos());
```

这条是在无头测试里暴露的：三个正向拖动用例全军覆没、只改了原点选择就全过。
**能无头跑的交互就用无头跑**，见 7.6。

---

## 7. 验证手段

这个项目有 17 个 `src/bin/` 工具，**每一个都是"某次调试需要反复看某个量"沉淀下来的**。
它们的价值远超写它们的成本。

### 7.1 逐字节回归（最重要的一条）

```bash
cargo run --release --bin paint_regress -- "D:\Photos\0425\照片\未命名导出"
```

它做两件事：
1. 用固定的两笔蒙版跑 `build_gain_map`，断言变化区域的行/列归一化范围符合几何预期；
   再用"智能蒙版开 vs 关"跑一遍，断言变化比例落在 2%–4% 之间——
   低了说明蒙版没生效，高了说明它漏进了暗部。
2. 用空蒙版跑完整转换，断言输出 SHA256 等于发布版：

```
DSC_0227 自动模式 SHA256 AD71D39AC5D610CEB6175535E1BD3062556C975BC0B8A69471B9AC22A022BC9F
空蒙版与 0.1.2 逐字节一致
```

**有了这条，"改动没有波及旧路径"就不再靠肉眼。** 为了不让 bin 引入 `sha2` 依赖，
我在里面手写了一份最小 SHA-256 —— 比加一个只在测试期用的依赖更划算。

### 7.2 结构自检

`heic_test` 会回读自己写的文件，检查 ftyp brand、XMP 标记数、
用 `heifer::hdr::decode_hdr_with_options` 反解后比对：

```
容器内 hdrgm XMP 1 处，hdrgm:Version 1 处
回读 5443x3629  headroom 4.0000
重建误差（亮度 ≥ 0.02）：平均 1.66%  P50 1.06%  P99 10.0%
HEIC 增益图保真 OK
```

其中"蒙版穿透"检查必须比较**峰值**而不是"SDR 白以上的像素数" ——
全局曲线本来就会提亮区域内像素，只看后者会漏判。

### 7.3 退化输入必须单独测

`black.jpg` / `dark.jpg` / `white.jpg` 三个 64×48 的合成图。
第一版 `heic_test` 对它们直接 bail（"蒙版区域没有出现任何超过 SDR 白的像素"），
但**这不是 bug**：纯黑图没有可提亮的高光，纯白图已在上限。

修法是区分"真的失败"与"输入没有代表性"：

```rust
let empty_gain = gain.data.iter().all(|&b| b == 0);
let saturated = inside_max_plain >= max_boost * 0.999;
```

### 7.4 界面验证

- 桌面：`EFRAME_SCREENSHOT_TO` + `Start-Process -Wait`，然后把截图 **Pillow 裁到 ≤540 宽再读** ——
  读 1980×1230 的原图经常返回纯色。
- Android：`adb exec-out screencap -p > x.png`，同样要先缩放。
- 判断"画面变了没有"不能靠眼睛，用 `ImageChops.difference` + `getbbox()` 求平均差：

```
canvas diff bbox (0,22,954,652)  平均差 130.375
```

- **`adb shell input tap` 用的是物理像素**。从半尺寸截图读出来的坐标要乘 2。

### 7.5 真机日志

Android 上遇到"看起来应该对但实际不对"，**先去 logcat 找对方的失败分支**，
比读规范有效得多。上面 6.6 就是靠这个定位的。

### 7.6 无头 UI 测试

`hist_drag_test` 不启动窗口，直接喂合成事件给 `egui::Context`：

```rust
let output = ctx.run_ui(raw, |ui| {
    egui::CentralPanel::default_margins().show(ui, |ui| {
        editor::histogram_panel(ui, &mut state, &hist, &mut settings, tone);
    });
});
```

要点：

- egui 0.36 里**没有** `Context::run`，只有 `run_ui(raw: RawInput, impl FnMut(&mut Ui))`。
- `raw` 每帧都要给 `screen_rect` 和 `time: Some(t)`，否则交互判定用的是零尺寸。
- 一次拖动是五帧：`PointerMoved(from)` → `PointerButton{pressed:true,pos:from}`
  → `PointerMoved(to)` ×2 → `PointerButton{pressed:false}`。少一帧 `drag_started`
  或 `drag_stopped` 就不触发。
- 用 `#[path = "../editor.rs"] mod editor;` 能直接把界面模块拉进来测，
  代价是会连带整个模块的私有项进编译，先加 `#![allow(dead_code)]` 省掉一堆警告。
- 面板把绘图区写进 `HistogramState::last_rect`，测试才能算出把手的屏幕坐标。

这套办法抓到了 6.20 最后那条 `drag_started` 的坑——纯靠截图是看不出来的。

`auto_mask_probe` 则是另一种"看得见"的验证：它把蒙版写成灰度 PNG、
把模拟 HDR 渲染写成彩色 PNG，同时打印各亮度带的均值。
量化（均值、`>0.05` 占比、亮/中/暗带均值）比"看着还行"可靠得多。

---

## 8. 发版流程

固定顺序，每一步都可复核：

1. 改版本号（`Cargo.toml`、`android-app/Cargo.toml`、`build.gradle` 的
   `versionCode` + `versionName`、两处 README 的下载链接）。
2. `cargo build --release --bins`（零警告）+ `cargo test --release --lib`（30 passed）。
3. `paint_regress` 通过（逐字节）。
4. `heic_test` 通过（若动了 HEIC 路径）。
5. 重拍文档截图，覆盖 `docs/screenshot-*.png` 与 `dist/界面.png`。
6. 构建 APK，`aapt2 dump badging` 核对版本号、`apksigner verify --print-certs` 核对证书。
7. 打 Windows zip（`CreateFromDirectory` 第 4 参数 `$false`）。
8. 提交并推送 —— **GitHub 连接不稳时用 relaxed 参数**：

```bash
git -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=120 push <url> main
```

9. `git tag` → push tag → POST release → 上传两个资产。
10. **无凭证重新下载一遍，核对 SHA256**。
11. 等 CI 两条 workflow 都 success。
12. 清理临时文件（我通常在 `D:\Photos\Ajpg2hdr` 下用 `_` 前缀命名临时物，删起来不会误伤仓库）。

---

## 9. 写给下一次的十二条

1. **先读依赖的源码，再动手**。示例代码很可能是过期的。
2. **`grep` 实现，不要只看枚举/feature**。零命中就是没有。
3. **解码类报错先怀疑边界扫描**，不是文件坏了。
4. **调参算法要钉住"结果量"**，否则两个参数会互相抵消，数字好看但没意义。
5. **`Arc` 里的 `&mut` 走 `Arc::make_mut`**，并且先把借用结果存进局部变量。
6. **一个布尔函数被两处调用时，先问是不是同一个问题**（`has_effect` vs `has_weight`）。
7. **"标准正确" ≠ "这个 App 能显示"**。先读对方的日志，再谈规范。
8. **逐字节回归比肉眼可靠一万倍**，值得为它手写一个 SHA-256。
9. **相对路径在 Windows 上会咬人**，一律绝对路径。
10. **界面上要提前说清楚限制**（比如 HEIC 在 ColorOS 上不显示 HDR），
    比事后解释省事得多。
11. **蒙版的峰值必须能到 1.0**。平滑和门限会把权重压到 0.7 上下，
    而 `w = (1-s) + s·M` 只有 `M=1` 才吃满上限——不归一就等于蒙版在削弱高光。
12. **把手就是参数**。拖拽类控件一旦有自己的自动规则，拖动时必须先接管，
    否则下一帧就被算回去，用户会觉得"拖不动"。

---

## 附：文档与数据

| 文件 | 内容 |
|---|---|
| `README.md` | 用户文档：用法、参数、输出结构、兼容性、已知限制 |
| `docs/gpu-acceleration.md` | GPU 加速可行性的实测论证 |
| `docs/development-notes.md` | 本文 |
| `docs/screenshot-dark.png` / `-light.png` | 界面截图（2560×1440） |
| `src/bin/profile.rs` | 分段计时，`docs/gpu-acceleration.md` 第一节的数据来源 |
| `src/bin/bench_*.rs` | 并发 / 编码器 / 线程缩放基准 |
| `src/bin/auto_mask_probe.rs` | 智能蒙版的直观与量化核对（写蒙版图 + 模拟 HDR 图） |
| `src/bin/hist_drag_test.rs` | 直方图交互的无头回归（合成鼠标事件） |
