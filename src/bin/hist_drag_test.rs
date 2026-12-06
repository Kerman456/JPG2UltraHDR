//! 直方图拖拽的无头验证：用合成的指针事件驱动 `histogram_panel`。
//!
//! 桌面截图会被别的窗口挡住，所以这里直接把 egui 跑在内存里，
//! 断言拖动确实改写了 `knee` / `max_boost`，并且会把 `auto_tone` 关掉。

// 整个 editor.rs 被 #[path] 引进来，但这里只用到直方图那一块。
#![allow(dead_code)]

use eframe::egui;
use jpg2ultrahdr::histogram::{self, Histogram};
use jpg2ultrahdr::{Settings, ToneParams};

#[path = "../editor.rs"]
mod editor;

fn tone_of(settings: &Settings) -> ToneParams {
    ToneParams {
        knee: settings.knee,
        max_boost: settings.max_boost,
        top_level: 1.0,
        top_stops: settings.max_boost.log2(),
    }
}

/// 造一张形状正常的直方图：中间调一个主峰，高光一段长尾。
fn sample_histogram() -> Histogram {
    let mut levels = Vec::new();
    for index in 0..20_000 {
        let t = index as f32 / 20_000.0;
        // 主峰在 0.42 附近，尾部拖到 0.98。
        levels.push(0.42 + (t - 0.5) * 0.9 * (t - 0.5).abs().sqrt());
    }
    for index in 0..2_000 {
        levels.push(0.90 + index as f32 / 20_000.0);
    }
    Histogram::from_levels(&levels)
}

struct Harness {
    ctx: egui::Context,
    state: editor::HistogramState,
    settings: Settings,
    hist: Histogram,
    time: f64,
}

impl Harness {
    fn new() -> Self {
        let mut settings = Settings::default();
        settings.auto_tone = true;
        settings.knee = 0.55;
        settings.max_boost = 3.0;
        Self {
            ctx: egui::Context::default(),
            state: editor::HistogramState::default(),
            settings,
            hist: sample_histogram(),
            time: 0.0,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (bool, Option<egui::Rect>) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(420.0, 400.0),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        self.time += 0.05;

        let mut changed = false;
        let mut plot = None;
        let settings = &mut self.settings;
        let state = &mut self.state;
        let hist = &self.hist;
        let tone = tone_of(settings);
        let _ = self.ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default_margins().show(ui, |ui| {
                changed = editor::histogram_panel(ui, state, hist, settings, tone);
            });
            plot = state.last_rect;
        });
        (changed, plot)
    }

    fn press(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        }]);
    }

    fn drag_to(&mut self, pos: egui::Pos2) -> bool {
        let (first, _) = self.frame(vec![egui::Event::PointerMoved(pos)]);
        let (second, _) = self.frame(vec![]);
        first || second
    }

    fn release(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }]);
        self.frame(vec![]);
    }
}

fn main() {
    let mut passed = 0;
    let mut failed = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        if ok {
            println!("  通过  {name}");
            passed += 1;
        } else {
            println!("  失败  {name}：{detail}");
            failed += 1;
        }
    };

    // ---- 1. 拖膝点：把提亮起点往左边拖到 0.30 附近 ----------------
    {
        let mut h = Harness::new();
        let (_, plot) = h.frame(vec![]);
        let plot = plot.expect("第一帧就应该记下绘图区");
        let from = plot.min.x + histogram::knee_position(tone_of(&h.settings)) * plot.width();
        let target_axis = 0.30 * histogram::SDR_SHARE;
        let to = plot.min.x + target_axis * plot.width();

        h.press(egui::pos2(from, plot.center().y));
        let changed = h.drag_to(egui::pos2(to, plot.center().y));
        h.release(egui::pos2(to, plot.center().y));

        let mut ok = true;
        let mut detail = String::new();
        if !changed {
            ok = false;
            detail.push_str("拖拽没有报告改动；");
        }
        if h.settings.auto_tone {
            ok = false;
            detail.push_str("自动推断没有被关掉；");
        }
        if (h.settings.knee - 0.30).abs() > 0.02 {
            ok = false;
            detail.push_str(&format!("knee 是 {:.3}，期望 0.30；", h.settings.knee));
        }
        if (h.settings.max_boost - 3.0).abs() > 1e-3 {
            ok = false;
            detail.push_str(&format!("max_boost 被误改成 {:.3}；", h.settings.max_boost));
        }
        if detail.is_empty() {
            detail = String::from("ok");
        }
        check("拖膝点改 knee 并关掉自动推断", ok, detail);
    }

    // ---- 2. 拖提亮上限：往右拖到 HDR 区间中部 --------------------
    {
        let mut h = Harness::new();
        h.settings.auto_tone = false;
        h.settings.knee = 0.55;
        h.settings.max_boost = 2.0;
        let (_, plot) = h.frame(vec![]);
        let plot = plot.expect("需要绘图区");
        let from = plot.min.x + histogram::boost_position(tone_of(&h.settings)) * plot.width();
        // HDR 区间中部：约 2.83×
        let mid = histogram::SDR_SHARE + (1.0 - histogram::SDR_SHARE) * 0.5;
        let to = plot.min.x + mid * plot.width();

        h.press(egui::pos2(from, plot.center().y));
        let changed = h.drag_to(egui::pos2(to, plot.center().y));
        h.release(egui::pos2(to, plot.center().y));

        let expected = histogram::boost_of_axis(mid);
        let mut ok = true;
        let mut detail = String::new();
        if !changed {
            ok = false;
            detail.push_str("拖拽没有报告改动；");
        }
        if (h.settings.max_boost - expected).abs() > 0.02 {
            ok = false;
            detail.push_str(&format!(
                "max_boost 是 {:.3}，期望 {:.3}；",
                h.settings.max_boost, expected
            ));
        }
        if (h.settings.knee - 0.55).abs() > 1e-3 {
            ok = false;
            detail.push_str("knee 被误改；");
        }
        if detail.is_empty() {
            detail = String::from("ok");
        }
        check("拖上限改 max_boost", ok, detail);
    }

    // ---- 3. 在空白处按下不应抓到任何把手 --------------------------
    {
        let mut h = Harness::new();
        h.settings.auto_tone = false;
        let (_, plot) = h.frame(vec![]);
        let plot = plot.expect("需要绘图区");
        // 左端远离两个把手。
        let from = plot.min.x + 0.02 * plot.width();
        let to = plot.min.x + 0.20 * plot.width();

        let before = (h.settings.knee, h.settings.max_boost);
        h.press(egui::pos2(from, plot.center().y));
        h.drag_to(egui::pos2(to, plot.center().y));
        h.release(egui::pos2(to, plot.center().y));

        let after = (h.settings.knee, h.settings.max_boost);
        check(
            "远离把手处拖拽不改参数",
            (before.0 - after.0).abs() < 1e-6 && (before.1 - after.1).abs() < 1e-6,
            format!("{before:?} -> {after:?}"),
        );
    }

    // ---- 4. 拖动结束后把手停在新位置，不会被自动推断拉回 ----------
    {
        let mut h = Harness::new();
        let (_, plot) = h.frame(vec![]);
        let plot = plot.expect("需要绘图区");
        let from = plot.min.x + histogram::knee_position(tone_of(&h.settings)) * plot.width();
        let to = plot.min.x + (0.78 * histogram::SDR_SHARE) * plot.width();
        h.press(egui::pos2(from, plot.center().y));
        h.drag_to(egui::pos2(to, plot.center().y));
        h.release(egui::pos2(to, plot.center().y));
        let landed = h.settings.knee;

        // 松手后再跑几帧，位置必须纹丝不动。
        for _ in 0..5 {
            h.frame(vec![]);
        }
        check(
            "松手后把手保持不动",
            (h.settings.knee - landed).abs() < 1e-6 && landed > 0.6,
            format!("landed={landed:.3} now={:.3}", h.settings.knee),
        );
    }

    // ---- 5. 越界拖动被夹在有效范围内 ------------------------------
    {
        let mut h = Harness::new();
        h.settings.auto_tone = false;
        let (_, plot) = h.frame(vec![]);
        let plot = plot.expect("需要绘图区");
        let from = plot.min.x + histogram::knee_position(tone_of(&h.settings)) * plot.width();

        h.press(egui::pos2(from, plot.center().y));
        h.drag_to(egui::pos2(plot.min.x - 200.0, plot.center().y));
        h.release(egui::pos2(plot.min.x - 200.0, plot.center().y));
        let low = h.settings.knee;

        let (_, plot) = h.frame(vec![]);
        let plot = plot.expect("需要绘图区");
        let from = plot.min.x + histogram::knee_position(tone_of(&h.settings)) * plot.width();
        h.press(egui::pos2(from, plot.center().y));
        h.drag_to(egui::pos2(plot.max.x + 400.0, plot.center().y));
        h.release(egui::pos2(plot.max.x + 400.0, plot.center().y));
        let high = h.settings.knee;

        check(
            "越界拖动被夹住",
            (0.0..=0.95).contains(&low) && (0.0..=0.95).contains(&high),
            format!("low={low:.3} high={high:.3}"),
        );
    }

    println!("\n{passed} 通过，{failed} 失败");
    if failed > 0 {
        std::process::exit(1);
    }
}
