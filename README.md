# JPG → Ultra HDR

把普通 SDR JPEG 照片转换成 **Ultra HDR** JPEG 的转换工具，同时提供 **Windows 桌面版**和 **Android 版**。

转换后的文件仍然是标准的、任何软件都能打开的 JPEG，只是额外附带了一张增益图（gain map）。
支持 HDR 的查看器（Windows 照片、Chrome / Edge、Google 相册、Pixel 手机等）会按增益图把高光提亮；
不支持的查看器看到的仍是完全正常的 SDR 画面，不会有任何色偏或异常。

Windows 版是单文件绿色程序，无需安装、无需 .NET 或 VC++ 运行库，双击即用。
两个平台共用同一套转换内核（`src/lib.rs`），只有界面层不同。

## 下载

不想自己编译的话，直接下打包好的版本：

> **Windows**：[JPG2UltraHDR-v0.1.6-windows-x64.zip](https://github.com/Kerman456/JPG2UltraHDR/releases/download/v0.1.6/JPG2UltraHDR-v0.1.6-windows-x64.zip) — 解压即用，含主程序、说明文档和两个检查工具。
>
> **Android**：[JPG2UltraHDR-0.1.6-arm64.apk](https://github.com/Kerman456/JPG2UltraHDR/releases/download/v0.1.6/JPG2UltraHDR-0.1.6-arm64.apk) — 直接装，需要 Android 10 或更高。

![深色主题](docs/screenshot-dark.png)

<details>
<summary>浅色主题</summary>

![浅色主题](docs/screenshot-light.png)

</details>

## 功能

- 批量转换：拖入文件或整个文件夹，按 CPU 与内存自动限制并发
- 实时预览：左侧点选文件，中间直接看原图
- 三档增益图分辨率（全 / 半 / 四分之一），体积与画质可权衡
- 可调提亮上限与提亮起点，也可以交给**自动推断**：按每张照片自身的亮度分布逐张算
- **智能高光蒙版**：不用手画，程序自己从亮度、反差、暗通道里找出真正该提亮的高光（白墙、天空、金属反光、霓虹灯），生成一张连续权重图，强度可无级调节
- **HDR 直方图**：像 Lightroom 那样显示亮度分布，并画出应用当前曲线后每个亮度落到的位置；直接拖图上的两个把手就能改提亮起点与上限
- **可输出 HEIC**（Windows 版）：走 HEVC 编码，体积约为 JPG 的 60%，代价是慢 4–5 倍
- **五类局部蒙版**：线性渐变、径向渐变、画笔、亮度范围、颜色范围。每个蒙版有自己的提亮上限与起点，可以叠加、减去、取交集
- **蒙版编辑器**：预览图上拖一下建蒙版，滚轮调羽化，画笔实时看得到笔触；面板里能改名、反转、调不透明度、切换跟随全局
- **HDR 模拟预览**：按当前蒙版与提亮参数模拟 HDR 观感，导出前就能判断效果
- 保留原始 EXIF / ICC；可选真正转换到 Display P3 并写入 P3 ICC
- 深 / 浅双主题，参数、输出目录、窗口尺寸与主题都会记忆到下次启动
- 已转换过的文件会被识别并跳过，不会重复叠加增益图

## 用法

### Windows 版

双击 `JPG转UltraHDR.exe`，然后：

- 把 JPEG 文件或整个文件夹**拖进窗口**
- 或点底部的「添加文件…」「添加文件夹…」
- 左侧点选文件可在中间预览
- 右侧调整参数，点右上角「开始转换」
- 想局部提亮：用中间的工具栏选一种蒙版（线性 / 径向 / 画笔 / 亮度 / 颜色），在预览图上拖一下
  就建好一个蒙版；右侧「蒙版」卡片里能改名字、组合方式、不透明度、羽化，以及它自己的提亮上限与起点

输出默认写到源文件同目录，文件名加 `_hdr` 后缀：`DSC_0227.jpg` → `DSC_0227_hdr.jpg`。
也可以把文件直接拖到 exe 图标上启动。

想要更小的文件，可以在「输出格式」里选 **HEIC**，得到 `DSC_0227_hdr.heic` —— 但会比 JPG 慢 4–5 倍，
20 MP 的一张大约 6–7 秒。注意一加 / OPPO / realme 的相册不显示 HEIC 的 HDR 效果，
这几家的手机请用 JPG，原因见「兼容性」一节。

### Android 版

1. 打开 app，点 **添加图片** → 系统文件选择器里可以多选 JPEG
2. 按需调整「转换设置」里的参数。滑块轻点即到位置，横向拖动连续调整；竖直滑动是滚动页面，不会误改数值
3. 点 **开始转换**，每张图片下方会显示结果：分辨率、增益图尺寸、峰值倍数、文件大小
4. 点 **保存到相册**，结果写入 `Pictures/JPG2UltraHDR`

想在手机上局部提亮：在图片列表里**点一下某张图**选中它，下面的「蒙版」卡片会出现预览；
选一种工具后在预览图上拖一下即可建蒙版，双指捏合能调羽化（画笔工具下是调笔尖大小）。
详见 [android-app/README.md](android-app/README.md)。
右上角的太阳/月亮按钮切换深色 / 浅色主题。

## 参数

| 参数 | 默认 | 含义 |
|---|---|---|
| 主图质量 | 92 | SDR 主图 JPEG 编码质量 |
| 增益图质量 | 90 | 增益图 JPEG 编码质量 |
| 增益图分辨率 | 半分辨率 | 全 / 半 / 四分之一。半分辨率在体积与画质间最平衡 |
| 输出格式 | JPG | JPG / HEIC。HEIC 体积约为 JPG 的 60%，但慢 4–5 倍，且仅 Windows 版支持；一加 / OPPO / realme 相册不显示 HEIC 的 HDR |
| 提亮上限 | 3.0× | HDR 显示时高光最亮可达 SDR 的多少倍。2–4 最自然，8 以上会明显失真 |
| 提亮起点 | 0.55 | 从哪个亮度开始参与提亮。越小则越多中间调被提亮 |
| 自动推断提亮参数 | 开 | 按每张照片自身的亮度分布算出上面两个值，逐张计算 |
| 智能高光蒙版 | 开 | 程序自己判断哪些像素算高光，只提亮那些；关掉就退回全局曲线的行为 |
| 智能强度 | 0.75 | 蒙版对全局曲线的改写程度。0 = 只看全局曲线，1 = 完全交给蒙版 |
| 蒙版工具 | 线性 | 线性 / 径向 / 画笔 / 亮度范围 / 颜色范围，在预览图上拖一下建蒙版 |
| 组合方式 | 叠加 | 蒙版之间怎么合：叠加 / 减去 / 交集 |
| 不透明度 | 100% | 这个蒙版的影响强度 |
| 羽化 | 按工具 | 边缘过渡宽度；滚轮或双指捏合可调 |
| 跟随全局提亮 | 关 | 打开后这个蒙版用全局的上限与起点，只决定「哪里」 |
| 笔刷半径 | 0.06 | 画笔笔尖半径，以图像宽度为单位，换分辨率不会变形 |
| 笔刷硬度 | 0.85 | 笔刷边缘的软硬；擦除时要用硬边才擦得干净 |
| 渐进式 JPEG | 开 | 渐进式编码，网络加载时逐层显示 |
| 保留原始 EXIF | 开 | 保留相机型号、拍摄时间、方向等 |
| 转换为 Display P3 | 关 | 把 BT.709 像素真正转换到 Display P3 并写入 P3 ICC |

## 它是怎么工作的

普通 JPEG 只有 SDR 信息，没有真正的 HDR 数据，所以增益图必须「推导」出来。这里的做法是：

1. 用 zune-jpeg 解码源图，取出像素、EXIF、ICC
2. 计算每个增益图采样块（半分辨率即 2×2 像素）中心点的感知亮度 `L`
3. 按一条平滑曲线推导提亮倍数：

   ```
   t    = smoothstep(knee, 1, srgb_oetf(L))
   gain = 1 + (max_boost - 1) · t
   ```

   暗部与中间调 `t ≈ 0`，倍数保持 1.0（画面完全不变）；越接近高光 `t → 1`，倍数越接近 `max_boost`。
4. 按 ISO 21496-1 的对数编码写成 8 位单通道增益图：
   `byte = 255 · ln(gain) / ln(max_boost)`
5. 交给 [ultrajpeg](https://github.com/jcayzac/ultrajpeg) 封装成完整的 Ultra HDR 容器

这条曲线正好是 `apply_gainmap` 解码时的逆运算，所以查看器重建出来的亮度就是预期值。

实测（DSC_0230，上限 3.0×）：50% 分位 1.00×，90% 分位 1.73×，99% 分位 2.75×，99.9% 分位 3.01×，
超过 1.0 线性亮度的像素占 7.8%——即暗部中间调原样不动，只有高光被推上去。

### 自动推断提亮参数

固定的「上限 + 起点」无法适应所有照片：室内暗调照片感知亮度只到 0.55 左右，
晴天风景能到 0.97，同一条曲线要么把大半个画面卷进提亮，要么完全碰不到高光。
所以默认改成逐张照片推断，思路不是猜那两个数字，而是**先钉住结果再反解**：

1. 取感知亮度直方图（按最长边抽样，20 MP 的照片也只统计约 25 万像素）
2. `P99.9` 是画面最亮内容的感知亮度——它就是「高光」的落点
3. 要求这块最亮内容在 HDR 里涨 `1.5` 档（≈ 2.8×），并且整条曲线的峰值不超过 4.0×
4. 峰值 4.0× 只够涨 2.0 档，所以 1.5 档必须落在曲线 `smoothstep` 的前 60%，
   反解出 `r ≈ 0.575`；起点因此不能高于 `(P99.9 - r) / (1 - r)`
5. 再取 `P95` 与这个上界中**较小**的那个作为起点，并限制在 `[0.40, 0.92]`

结果：最亮内容的增益在 17 张实拍样片里全部落在 1.50 档（原设计目标），
峰值倍数只在「高光很窄」（`P99.9` 贴近 `P95`）时才升到 4.0×，
整幅画面的平均增益 1.02–1.10×——也就是改动集中在最顶部那几个百分点：
`≥0.5` 档的像素占 1.3%–9.9%。同一张照片重复转换得到完全相同的增益图。

### 局部蒙版

自动推断和固定参数都是**全局曲线**：整幅画面共用一条提亮曲线。真实照片里最需要提亮的
往往只是局部——窗户、灯泡、天空、水面反光。全局曲线把起点压低会让整片中间调一起变亮，
保持起点又会碰不到那些小块高光。

所以加了一套局部蒙版，它和全局曲线是**叠加**关系。五种形状：

| 形状 | 怎么定范围 | 适合 |
|---|---|---|
| 线性渐变 | 拖一条线，从起点过渡到终点 | 天空压暗 / 边缘提亮 |
| 径向渐变 | 从一个中心拖出椭圆 | 灯泡、人脸、主体 |
| 画笔 | 手指或鼠标涂抹，带大小 / 硬度 / 不透明度 | 不规则的窗户、反光 |
| 亮度范围 | 按像素亮度选一段区间（带过渡） | 「只提亮暗部」「只动高光」 |
| 颜色范围 | 按色相 + 饱和度选范围（带过渡） | 只动天空的蓝、只动暖色的灯 |

每个蒙版合到画面上的方式是：

```
权重 w  = 形状算出的覆盖度 × 不透明度      （w ∈ 0..1）
本层增益 = 1 + (本层上限 - 1) · curve(亮度, 本层起点)
最终增益 = 全局增益 + w · (本层增益 - 全局增益)
```

也就是 `Final_Gain = Base_Gain + w · (Mask_Gain - Base_Gain)`：`w = 0` 的地方完全保留全局
曲线，`w = 1` 的地方完全按这一层自己的曲线，中间平滑过渡。

多层之间可以选三种组合方式：

- **叠加**（默认）：`coverage += w · (1 - coverage)`，不会越叠越亮，最多收敛到 1
- **减去**：`coverage *= 1 - w`，把下面已经选中的区域挖掉
- **交集**：先把这一层的权重乘上下面的覆盖度（`w · coverage`），只在下面已选中的区域里生效

几点设计上的取舍：

- **坐标归一化**：蒙版存的是百分比位置，不是像素位置。画一次，批量里每张图（哪怕分辨率不同）
  都在同一相对位置生效，输出增益图选全尺寸还是四分之一也不影响。
- **半径以图像宽度为单位**：屏幕上看起来是圆的，导出到任何分辨率都保持形状。
- **新蒙版的上限不超过全局**：增益图用对数刻度编码，一旦某个蒙版把上限抬高，整张图的
  刻度就变了，所有字节都要重编码（实测 89.6% 的行都会变）。新蒙版因此只把起点压低 0.15，
  靠这个变亮；确实需要更高上限时在面板里手动调，那是有意的整幅重排。
- 蒙版会写进设置文件（`masks=` 一行），重开程序还在；它和上面一样是**全局**的一份。
  旧版本的 `paint=` 会自动迁移成第一层画笔蒙版。
- 预览与全分辨率重算是分开的：拖动时只更新低分辨率预览图，松手 0.15 秒后才标记需要重算，
  真正全分辨率计算发生在点「开始转换」时。

### 智能高光蒙版

手绘蒙版解决了「我不想整幅变亮」，但每张照片都画一遍太累，而且很多时候你想说的其实是
同一句：**「把真正亮的东西提亮」**。这一层就交给程序自己判断。

它不猜「哪里亮」，而是同时看四条互补的证据，任何一条足够强就把权重抬起来：

| 证据 | 怎么算 | 它负责什么 |
|---|---|---|
| 绝对亮度 | `smoothstep(L, 0.62, 0.96)` | 平坦的亮云、亮天空，反差为零但确实该亮 |
| 多尺度反差 | `L − box_mean(L)` 在 r=6 与 r=24 上的正响应 | 灯泡、金属反光（小半径）与亮区边缘（大半径） |
| 暗通道支持 | 窗口内 `min(R,G,B)` 的最小值，乘一个饱和度折扣 | 白墙、雾、逆光里"又亮又中性"的区域，纯反差检测对它们没反应 |
| 饱和灯光 | `max(R,G,B)` 高且局部有反差 | 霓虹灯、彩色 LED —— 它们有一个通道接近 0，暗通道会漏掉 |

四支各自过 `smoothstep` 后按"证据 OR"合成（`1 − ∏(1 − eᵢ)`），乘一道亮度门限，
再做半径 1 的灰度闭运算填掉针孔，最后把最高的一段归一到满档——否则平滑会把峰值压到
0.7 左右，`max_boost` 永远吃不满。

算出来的是一张连续的 `0..1` 权重图 `M`，压进**对数**增益域，而不是直接乘：

```
w         = (1 − s) + s · M              s = 智能强度
auto_gain = exp2(w · log2(base_gain))
```

在对数域插值的好处是 `s` 从 0 扫到 1 时，变化是均匀的"档数"，不会像线性域那样
在 `s` 大的一侧突然加速。`M = 0` 的像素只剩 `s` 比例的提亮，`M = 1` 的保持满档；
`s = 0` 时 `w ≡ 1`，结果与关掉蒙版逐字节相同——这条恒等式是回归测试的锚点。

几个实现上的取舍：

- **固定在工作分辨率上算**（长边 1024）。半径 6/24 因此是固定的视觉尺度：一张 12 MP
  和一张 50 MP 的照片得到同样粗细的结果，代价也与原图大小无关，实测约 41 ms。
- **不是逐像素定义域变换**：它乘在已有增益上，所以和手绘蒙版是叠加关系，不是替代。
  顺序是先算全局曲线 → 智能蒙版改写 → 手绘蒙版再在结果上 lerp。
- **预览里能直接看**：工具栏的「智能蒙版」用青色画它，和手绘蒙版的琥珀色区分开。

### 亮度直方图

右栏最上面是直方图，横轴不是均匀的亮度，而是**分段**的：

- 左边 74% 是 SDR 区间，按 sRGB 编码后的感知亮度排布——和眼睛的感受一致；
- 右边 26% 是 HDR 扩展区间，按 `log2` 排布，刻度固定为 1×–8×。

纵轴取平方根，否则最高的那根柱子会把其余全压平。灰柱是原始分布，蓝线是**应用当前曲线后
每个亮度落到哪里**——两条曲线之间的横向距离就是提亮量，落到右侧淡蓝区域的部分就是
超过 1.0 的 HDR 亮度。

图上两个把手就是两个参数：

- **黑色竖线**是提亮起点 `knee`，左右拖动即可。往左会让更多中间调参与提亮。
- **琥珀色竖线**是提亮上限 `max_boost`，在 HDR 区间里拖动。

拖动时程序会自动把「自动推断提亮参数」关掉——把手本身就是那个参数，不关掉的话
下一帧自动规则会重新算出位置、把手就被拽回去了。预览每帧跟着更新，全分辨率重算
被 `RebuildTimer` 压到松手 0.35 秒之后。

## 输出文件结构

默认输出是 Ultra HDR JPEG（SDR 主图 + 增益图，靠 MPF 拼在同一个文件里）：

```
SOI
 ├ APP0   JFIF
 ├ APP1   EXIF（原样保留）
 ├ APP1   XMP —— Ultra HDR 容器描述
 ├ APP2   ISO 21496-1（主图侧版本标记）
 ├ APP2   MPF —— 声明这是一张两图容器
 ├ APP11  COLOR —— 显式色域标记（仅当源文件没有 ICC 时写入）
 ├ DQT/SOF/DHT/SOS…  SDR 主图（真正的画面）
 └ 增益图 JPEG（半分辨率、单通道灰度）
```

### HEIC 输出

选 HEIC 时改用另一条通路：SDR 主图和 HDR 画面一起交给 [heifer](https://crates.io/crates/heifer)
（纯 Rust 的 HEVC 编码器），由它写成 ISO 21496-1 的 `tmap` 增益图项：

```
ftyp   brand = heic
meta   hdlr / pitm / iloc / iinf / iref / grpl / iprp
       ├ hvc1 × N   主图，按 512×512 网格分块编码
       └ map        增益图项（tmap 指向主图）
mdat   压缩后的 HEVC 码流
```

我们先把 `HDR = srgb_eotf(SDR) × gain` 逐像素算好再交出去 —— 这样每通道的 HDR/SDR 比值恒等于
`gain`，heifer 从比值反推出来的增益图和我们自己算的完全一致，蒙版的影响原样保留。实测回读比对：
平均相对误差 1.5%，P50 0.46%，P99 17.7%（误差来自 HEVC 对增益图的量化，不是公式偏差）。

## 兼容性

- **支持 HDR 的查看器**：按增益图渲染，高光更亮更有层次
- **普通查看器**（画图、旧版看图软件、网页）：只读第一张 JPEG，照常显示 SDR 画面
- 与 Google 的 Ultra HDR / Adobe 的增益图规范兼容（ISO 21496-1 + `hdrgm` XMP + MPF）

### JPG 与 HEIC 的兼容范围不同

JPG 输出是 Google Ultra HDR 的标准封装，兼容面最广；HEIC 输出是 ISO 21496-1 的标准封装
（`tmap` 增益图项 + `hdrgm` XMP 双写，与 Android 官方文档建议一致），在 Apple 生态、
Chrome、以及 Android 15 及以上的原生 `ImageDecoder` 上都正常。

**例外是一加 / OPPO / realme 的相册。** 实测（一加 15T + ColorOS 相册 17.24.72）它在打开我们的
HEIC 时直接报：

```
W/GainmapDecodeHelper: findGainmapOffset. Failed. no jpegSections.
E/ImageHdr: gainmap decode failed!
```

从相册 APK 里能读到它找增益图的完整链路是「扫描 JPEG 分段 → 读 MPF → 读主图 XMP」，
`jpegSections` 是硬要求。HEIC 里没有 JPEG 分段，于是它判定「没有增益图」，按普通 SDR 照片显示 ——
文件里的 `tmap` 和 XMP 它都没读。这几家相机自己拍的 HDR 照片用的是私有 **ProXDR** 封装
（HEIC 基图 + 追加的裸 JPEG 增益图 + 文件尾一段 `jxrs` JSON 清单），并不是 ISO 21496-1。

所以：**要在这三类手机上看到 HDR，请输出 JPG。**

## 已知限制

- 增益图是**推导**出来的，不是真实拍摄的 HDR 信息。它做的是「让高光更亮」，不会凭空恢复已经过曝死白的细节。
- 已经在高光处削顶到 255 的区域，提亮后仍然是纯色块。
- 转换会重新编码主图，因此与原图有约 1–2/255 的平均像素差（JPEG 重编码损失）。想进一步减小可把主图质量调到 96–100。
- 目前只处理 JPEG 输入；PNG / HEIC / RAW 会先提示失败。
- HEIC 输出有两个固定限制（heifer 决定的，绕不过去）：增益图一律写成**半分辨率**，所以「增益图分辨率」
  选全尺寸或四分之一时会被采样到半尺寸；编码速度比 JPG 慢 4–5 倍。HEIC 也只在 Windows 版提供，
  安卓版即使配置文件里写着 `format=heic` 也会退回 JPG 并提示。
- **一加 / OPPO / realme 的相册不显示 HEIC 的 HDR 效果**（其余查看器正常）。原因见上面
  「JPG 与 HEIC 的兼容范围不同」—— 它的增益图查找要求文件里存在 JPEG 分段，而 HEIC 按定义没有。
  这不是元数据写错，是对方走了私有 ProXDR 通路；这些手机上请用 JPG 输出。

## 从源码构建

### Windows 版

需要 Rust 1.95 或更新的稳定版。

```bash
cargo build --release
# 产物：target/release/jpg2ultrahdr.exe
```

`.cargo/config.toml` 里给 MSVC 目标打开了 `+crt-static`，所以发布版不依赖 VCRUNTIME140.dll，
拷到任何 Windows 10 / 11 机器上都能直接跑。

### Android 版

见 [android-app/README.md](android-app/README.md)。需要 JDK 21、Android SDK 35、
NDK 27.3.13750724、`cargo-ndk`、rustup target `aarch64-linux-android`、Gradle 8.5，
然后：

```powershell
cd android-app
.\build-android.ps1 -Release
```

## 附带工具

`src/bin/` 下有几个开发期用的小工具，`cargo build --release` 会一并构建：

```bash
# 打印容器结构、增益图统计，并按 1.0/1.5/2.0 倍显示亮度重建 HDR
cargo run --release --bin inspect_hdr -- photo_hdr.jpg

# 量化核对各亮度分位的实际提亮倍数
cargo run --release --bin highlight_check -- photo_hdr.jpg 3.0

# 边界与健壮性测试（1×1、极端长宽比、灰阶、损坏文件、重复转换）
cargo run --release --bin edge_test

# 转换 + 回读验证
cargo run --release --bin verify -- src.jpg dst.jpg 3.0

# Display P3 路径冒烟测试
cargo run --release --bin p3_test -- src.jpg dst.jpg

# 蒙版系统自检：缩略图、编码往返、覆盖范围、橡皮擦、新蒙版默认值
cargo run --release --bin paint_test -- src.jpg

# 蒙版回归：确认空蒙版输出与发布版逐字节一致
cargo run --release --bin paint_regress -- "D:\Photos\0425\照片\未命名导出"

# 自动推断参数核对：逐张打印算出来的起点与上限
cargo run --release --bin tone_probe -- "D:\Photos\0425\照片\未命名导出"

# 智能蒙版上下限核对：打印均值与各亮度带的响应，并写出蒙版图与模拟 HDR 图
cargo run --release --bin auto_mask_probe -- "D:\Photos\0425\照片\未命名导出" out

# 直方图交互回归：用合成鼠标事件确认两个把手能改对参数
cargo run --release --bin hist_drag_test

# HEIC 保真自检：编码后回读，比对增益图、蒙版穿透与重建误差
cargo run --release --bin heic_test -- src.jpg

# 打印 HEIC 容器里的头空间与 XMP（排查播放器不识别 HDR 用）
cargo run --release --bin heic_probe -- photo_hdr.heic

# 性能剖析：逐阶段计时，看时间到底花在哪
cargo run --release --bin profile -- src.jpg

# 并发与编码器基准（文档 docs/gpu-acceleration.md 的数据来源）
cargo run --release --bin bench_concurrency -- src.jpg jpg "1,2,4,8,16"
cargo run --release --bin bench_encode_split -- src.jpg
cargo run --release --bin bench_heifer_threads -- src.jpg
```

## 实现说明

### 为什么不用 `ultrajpeg::decode` 读源文件

`ultrajpeg` 0.5.0-rc8 用 `find_jpeg_boundaries` 把文件切成码流，而它会把相机 JPEG 里
嵌在 EXIF 中的缩略图误判成第二张图，于是主图被截断、解码直接报
`I/O errors Not enough bytes, expected 1 but found 0`。

所以本项目绕开了它的解码路径：用 zune-jpeg 整文件解码拿到像素和原始 EXIF / ICC，
只在最后的封装环节交给 `ultrajpeg::encode`（它只写不切，没有这个问题）。
`src/bin/diag.rs` 就是当时定位这个 bug 留下的诊断工具。

### 为什么增益图是自己算的

`ultrajpeg::compute_gain_map` 内部把 `max_content_boost` 硬编码成 6.0 且不可调，
而且需要先构造一张浮点 HDR 图（每像素 8–16 字节）。这里改为直接按同样的公式
逐块算出 8 位单通道增益图，既能把提亮上限开放给用户，内存占用也只有增益图本身的大小。

### 为什么 HEIC 用 heifer 而不是 libultrahdr

Google 的 libultrahdr 从 2.0.0（2026-08）才开始支持 HEIF 输出，而且那条规定很硬：
`lib\src\ultrahdr_api.cpp` 里写着「heif/avif encoding is supported only with raw intents」——
它只接受原始像素，让你自己算好的增益图进不去。我们的蒙版正是在增益图上做文章，
这条路直接堵死。另外 libultrahdr 2.x 的 HEIF 默认要 `UHDR_BUILD_DEPS=ON` 静态编一份
打过 ISO 21496-1 补丁的 libheif 进去，Windows 上还得配 x265 / nasm。

`heifer` 是纯 Rust、零 C 依赖（`cargo tree` 里没有 `cc` / `-sys` / `bindgen` / `cmake`），
自己实现了 HEVC 编码和 ISO 21496-1 的写入。它虽然没有「直接塞一张增益图」的 API，
但从 `(SDR, HDR)` 反推的公式是确定的，我们把 HDR 按 `linear(SDR) × gain` 构造好交过去，
存进去的就是同一张图。

### 为什么没有用 GPU 加速

结论是不值得，完整论证与实测数据见 [`docs/gpu-acceleration.md`](docs/gpu-acceleration.md)。
一句话版本：单张 JPG 的 1.2 秒里 90% 是单线程熵编码，而 GPU 的 JPEG 编码器不支持渐进式
（改基线会让文件更大、还丢掉渐进式加载）；HEIC 那边已经把 24 核用满、1 到 24 线程提速 10.8 倍，
属于算力不够而不是没并行，但 NVENC 只能出视频码流、拼不出 HEIF 静帧容器。
真正值得做的是三条 CPU 优化，文档最后有排序。

## 技术栈

| 部分 | 技术 |
|---|---|
| 转换内核（共用） | Rust · ultrajpeg 0.5.0-rc8（Ultra HDR 封装）· zune-jpeg 0.5（解码）· mozjpeg-rs 0.9（编码） |
| HEIC 输出（仅 Windows） | heifer 0.5（纯 Rust HEVC 编码 + ISO 21496-1） |
| Windows 界面 | eframe / egui 0.36 + modern-egui 0.2 |
| Android 界面 | egui 0.35（含 `vendor/egui` 触摸补丁）+ egui-android-framework 0.4.0-alpha.4 |

## 目录结构

```
src/               转换内核 + Windows 界面 + 开发工具
  lib.rs           解码、增益图推导、Ultra HDR 封装（两个平台共用）
  highlight.rs     智能高光蒙版（暗通道 + 多尺度反差 + 形态学闭运算）
  histogram.rs     亮度直方图的数据与分段横轴映射
  mask.rs          五类蒙版的形状、权重与合成
  heic.rs          HEIC 输出（heifer，仅桌面端）
  editor.rs        Windows 蒙版编辑器与直方图面板
  main.rs          Windows GUI
  config.rs        设置持久化
  bin/             诊断与小工具
android-app/       Android 工程（独立 crate，依赖 ../ 的内核）
  src/lib.rs       界面逻辑（M3）
  src/design.rs    Material Design 3 组件库
  src/mask_ui.rs   蒙版编辑器
  android/         Gradle 工程
  vendor/egui      打过触摸滚动补丁的 egui 0.35
docs/              截图、GPU 论证、开发流程与踩坑记录
```

想看这个项目是怎么一步步做出来的、中间踩了哪些坑，见
[`docs/development-notes.md`](docs/development-notes.md)。

## 许可

MIT OR Apache-2.0，任选其一。
