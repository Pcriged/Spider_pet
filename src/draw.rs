//! Paints one frame of the spider into a square, premultiplied RGBA pixmap centred on its body.
use crate::body::{side, Stance};
use crate::style::{mix, Hat, Pattern, Style};
use crate::mind::{Button, Effect, Fx, Mind, Mood, Page, Rect};
use crate::vec2::{v, Rng, V};
use crate::ball::Ball;
use crate::fly::{Flight, Fly};
use crate::web::{Kind, Web, GAUGE_RADIUS};
use fontdue::Font;
use tiny_skia::*;

/// Half the canvas width in body units: room for a leap, a tapped target and a speech bubble.
pub const HALF: f32 = 165.0;

/// How far behind its middle the abdomen starts.
const WAIST: f32 = 2.5;

pub struct Painter {
    pub style: Style,
    font: Option<Font>,
    abdomen_fur: Vec<(f32, f32, f32)>,
    head_fur: Vec<(f32, f32, f32)>,
}

const INK: [u8; 3] = [34, 33, 40];
const JADE: [u8; 3] = [64, 214, 170];

fn rgba(c: [u8; 3], a: f32) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8)
}
fn solid(c: [u8; 3], a: f32) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    p.set_color(rgba(c, a));
    p
}
fn round(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }
}

/// Drawing surface that takes points in screen pixels.
struct Sheet<'a> {
    pm: &'a mut Pixmap,
    origin: V,
}
impl Sheet<'_> {
    fn at(&self, p: V) -> V {
        p - self.origin
    }
    fn dot(&mut self, p: V, r: f32, paint: &Paint) {
        let p = self.at(p);
        if let Some(path) = PathBuilder::from_circle(p.x, p.y, r.max(0.1)) {
            self.pm.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    fn ring(&mut self, p: V, r: f32, w: f32, paint: &Paint) {
        let p = self.at(p);
        if let Some(path) = PathBuilder::from_circle(p.x, p.y, r.max(0.1)) {
            self.pm.stroke_path(&path, paint, &round(w), Transform::identity(), None);
        }
    }
    fn line(&mut self, pts: &[V], w: f32, paint: &Paint) {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            let p = self.at(*p);
            if i == 0 { b.move_to(p.x, p.y) } else { b.line_to(p.x, p.y) }
        }
        if let Some(path) = b.finish() {
            self.pm.stroke_path(&path, paint, &round(w), Transform::identity(), None);
        }
    }
    fn round_rect(&mut self, min: V, size: V, r: f32, fill: &Paint, edge: Option<(&Paint, f32)>) {
        let m = self.at(min);
        let (x0, y0, x1, y1) = (m.x, m.y, m.x + size.x, m.y + size.y);
        let mut b = PathBuilder::new();
        b.move_to(x0 + r, y0);
        b.line_to(x1 - r, y0);
        b.quad_to(x1, y0, x1, y0 + r);
        b.line_to(x1, y1 - r);
        b.quad_to(x1, y1, x1 - r, y1);
        b.line_to(x0 + r, y1);
        b.quad_to(x0, y1, x0, y1 - r);
        b.line_to(x0, y0 + r);
        b.quad_to(x0, y0, x0 + r, y0);
        b.close();
        if let Some(path) = b.finish() {
            self.pm.fill_path(&path, fill, FillRule::Winding, Transform::identity(), None);
            if let Some((paint, w)) = edge {
                self.pm.stroke_path(&path, paint, &round(w), Transform::identity(), None);
            }
        }
    }
}

/// Body-local drawing: +x forward, scaled and rotated onto the sheet.
struct Part<'a, 'b> {
    sheet: &'a mut Sheet<'b>,
    tf: Transform,
    light: V,
}
impl Part<'_, '_> {
    fn oval(&mut self, c: V, rx: f32, ry: f32, paint: &Paint) {
        if let Some(path) = Rect4::from_xywh(c.x - rx, c.y - ry, rx * 2.0, ry * 2.0).and_then(PathBuilder::from_oval) {
            self.sheet.pm.fill_path(&path, paint, FillRule::Winding, self.tf, None);
        }
    }
    fn shaded(&mut self, c: V, rx: f32, ry: f32, base: [u8; 3], glow: [u8; 3]) {
        let hot = c + self.light * (rx.min(ry) * 0.55);
        let stops = vec![GradientStop::new(0.0, rgba(glow, 1.0)), GradientStop::new(0.55, rgba(mix(base, glow, 0.25), 1.0)), GradientStop::new(1.0, rgba(base, 1.0))];
        let shader = RadialGradient::new(Point::from_xy(hot.x, hot.y), Point::from_xy(hot.x, hot.y), rx.max(ry) * 1.35, stops, SpreadMode::Pad, Transform::identity());
        let mut p = solid(base, 1.0);
        if let Some(sh) = shader {
            p.shader = sh;
        }
        self.oval(c, rx, ry, &p);
    }
    fn fur(&mut self, c: V, r: V, hairs: &[(f32, f32, f32)], long: f32, color: [u8; 3], alpha: f32) {
        if long <= 0.02 {
            return;
        }
        let mut b = PathBuilder::new();
        for &(a, len, skew) in hairs {
            let dir = v(a.cos() * r.x, a.sin() * r.y);
            let root = c + dir * 0.86;
            let tip = c + dir * (1.0 + len * long) + v(-skew * long, 0.0);
            b.move_to(root.x, root.y);
            b.line_to(tip.x, tip.y);
        }
        if let Some(path) = b.finish() {
            self.sheet.pm.stroke_path(&path, &solid(color, alpha), &round(0.9), self.tf, None);
        }
    }
    /// Everything after this is drawn `k` times as large, seen from `hub`.
    fn grow(&mut self, hub: V, k: f32) {
        if k != 1.0 {
            self.tf = self.tf.pre_translate(hub.x, hub.y).pre_scale(k, k).pre_translate(-hub.x, -hub.y);
        }
    }
    fn stroke(&mut self, path: PathBuilder, w: f32, paint: &Paint) {
        if let Some(path) = path.finish() {
            self.sheet.pm.stroke_path(&path, paint, &round(w), self.tf, None);
        }
    }
    /// A filled shape with an edge around it.
    fn shape(&mut self, pts: &[V], fill: [u8; 3], edge: [u8; 3]) {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            if i == 0 { b.move_to(p.x, p.y) } else { b.line_to(p.x, p.y) }
        }
        b.close();
        if let Some(path) = b.finish() {
            self.sheet.pm.stroke_path(&path, &solid(edge, 1.0), &round(2.0), self.tf, None);
            self.sheet.pm.fill_path(&path, &solid(fill, 1.0), FillRule::Winding, self.tf, None);
        }
    }
}
use tiny_skia::Rect as Rect4;

fn make_fur(n: usize, longest: f32, seed: u32) -> Vec<(f32, f32, f32)> {
    let mut r = Rng::new(seed);
    (0..n).map(|i| ((i as f32 + r.unit()) / n as f32 * std::f32::consts::TAU, r.range(0.05, longest), r.range(0.0, 2.2))).collect()
}

impl Painter {
    pub fn new(accent: [u8; 3], font_bytes: Option<Vec<u8>>) -> Self {
        Painter {
            style: Style { accent, ..Style::default() },
            font: font_bytes.and_then(|b| Font::from_bytes(b, fontdue::FontSettings::default()).ok()),
            abdomen_fur: make_fur(110, 0.2, 77),
            head_fur: make_fur(70, 0.17, 991),
        }
    }

    pub fn canvas_px(s: f32) -> u32 {
        (HALF * 2.0 * s).ceil() as u32
    }
    /// Top-left screen pixel of the canvas for the spider's present position.
    pub fn origin(mind: &Mind) -> V {
        let half = Self::canvas_px(mind.body.s) as f32 / 2.0;
        v((mind.body.pos.x - half).floor(), (mind.body.pos.y - half).floor())
    }

    /// Just the spider, sitting still in the middle of a square of `n` pixels.
    pub fn portrait(&self, s: f32, n: u32, heading: f32) -> Option<Pixmap> {
        let area = Rect { min: v(-500.0, -500.0), max: v(500.0, 500.0) };
        let mut model = Mind::new(area, s, 3);
        model.stop();
        model.body = crate::body::Body::new(v(0.0, 0.0), s);
        model.body.heading = heading;
        model.body.abdomen = heading;
        model.body.plant_all();
        let full = Self::canvas_px(s).max(n);
        let mut pm = Pixmap::new(full, full)?;
        self.paint(&mut pm, &model, area);
        let inset = ((full - n) / 2) as i32;
        pm.clone_rect(IntRect::from_xywh(inset, inset, n, n)?)
    }

    pub fn paint(&self, pm: &mut Pixmap, mind: &Mind, screen: Rect) {
        pm.fill(Color::TRANSPARENT);
        let sheet = &mut Sheet { pm, origin: Self::origin(mind) };
        for e in mind.effects.iter().filter(|e| matches!(e.fx, Fx::Ripple { .. } | Fx::Squiggle { .. } | Fx::Here { .. } | Fx::Halt { .. } | Fx::Dust { .. } | Fx::Chevron { .. })) {
            self.effect(sheet, e, mind.body.s);
        }
        if let Some(page) = &mind.page {
            self.page(sheet, page, mind.body.s);
        }
        self.shadow(sheet, mind);
        if mind.health.loaded && mind.body.stance != Stance::Dead {
            self.sack(sheet, mind);
        }
        self.spider(sheet, mind);
        for e in mind.effects.iter().filter(|e| !matches!(e.fx, Fx::Ripple { .. } | Fx::Squiggle { .. } | Fx::Here { .. } | Fx::Halt { .. } | Fx::Dust { .. } | Fx::Chevron { .. })) {
            self.effect(sheet, e, mind.body.s);
        }
        if let Some((text, left)) = &mind.bubble {
            self.speech(sheet, mind, text, left.min(0.25) / 0.25, screen);
        } else if let Some(name) = &mind.name {
            let s = mind.body.s;
            self.chip(sheet, name, mind.body.pos + v(0.0, if mind.body.pos.y + 74.0 * s > screen.max.y { -58.0 } else { 58.0 }) * s, 10.5 * s);
        }
    }

    /// Paints the web into its own canvas, whose top left is `web.min`.
    pub fn paint_web(&self, pm: &mut Pixmap, web: &Web, spinneret: Option<V>, s: f32) {
        pm.fill(Color::TRANSPARENT);
        const SHADES: usize = 5;
        let mut strands: [[PathBuilder; SHADES]; 4] = Default::default();
        let mut dew = PathBuilder::new();
        for (i, t) in web.threads.iter().enumerate() {
            let shade = (t.opacity() * SHADES as f32).ceil() as usize;
            if shade == 0 {
                continue;
            }
            let (a, b) = (web.nodes[t.a].at - web.min, web.nodes[t.b].at - web.min);
            let family = match t.kind {
                Kind::Frame | Kind::Radius => 0,
                Kind::Spiral => 1,
                Kind::Arrow => 2,
                Kind::Ink => 3,
            };
            let path = &mut strands[family][shade - 1];
            path.move_to(a.x, a.y);
            if t.kind == Kind::Spiral && web.intact() {
                // Capture threads dip toward the hub between radii.
                let mid = a.lerp(b, 0.5).lerp(web.hub - web.min, 0.035);
                path.quad_to(mid.x, mid.y, b.x, b.y);
            } else {
                path.line_to(b.x, b.y);
            }
            if t.kind == Kind::Spiral && i % 7 == 0 && shade == SHADES {
                dew.push_circle(b.x, b.y, 1.3 * s);
            }
        }
        if let (Some(from), Some(tip)) = (web.paying_out_from(), spinneret) {
            let (a, b) = (from - web.min, tip - web.min);
            strands[0][SHADES - 1].move_to(a.x, a.y);
            strands[0][SHADES - 1].line_to(b.x, b.y);
        }
        // Dark edging keeps white silk visible on white windows.
        let rings = if web.is_gauge() { (1.7, 1.0, self.style.accent) } else { (0.8, 0.78, [238, 242, 252]) };
        let looks = [(1.15, 0.92, [238, 242, 252]), rings, (3.0, 1.0, self.style.accent), (4.2, 1.0, [255, 255, 255])];
        for (paths, (width, alpha, silk)) in strands.into_iter().zip(looks) {
            for (shade, path) in paths.into_iter().enumerate() {
                let Some(path) = path.finish() else { continue };
                let a = alpha * (shade + 1) as f32 / SHADES as f32;
                pm.stroke_path(&path, &solid([28, 30, 44], a * if width > 4.0 { 0.72 } else { 0.42 }), &round(width * s + if width > 4.0 { 3.2 * s } else { 0.9 }), Transform::identity(), None);
                pm.stroke_path(&path, &solid(silk, a), &round(width * s), Transform::identity(), None);
            }
        }
        if let Some(path) = dew.finish() {
            pm.fill_path(&path, &solid([255, 255, 255], 0.95), FillRule::Winding, Transform::identity(), None);
        }
        if let (Some(caption), false) = (&web.caption, web.torn) {
            let sheet = &mut Sheet { pm, origin: web.min };
            self.chip(sheet, caption, web.hub + v(0.0, (GAUGE_RADIUS + 20.0) * s), 13.0 * s);
        }
    }
    /// A small label centred on `at`.
    fn chip(&self, sheet: &mut Sheet, text: &str, at: V, px: f32) {
        if self.font.is_none() || text.is_empty() {
            return;
        }
        let mut text = text.to_string();
        while self.text_width(&text, px) > px * 14.0 {
            text.pop();
        }
        let w = self.text_width(&text, px);
        let size = v(w + px * 1.3, px * 1.75);
        sheet.round_rect(at - size * 0.5, size, size.y * 0.45, &solid([28, 27, 36], 0.88), Some((&solid(self.style.accent, 0.95), px * 0.1)));
        self.text(sheet, &text, v(at.x - w / 2.0, at.y + px * 0.35), px, [248, 244, 236], 1.0);
    }

    pub fn ball_canvas_px(s: f32) -> u32 {
        (56.0 * s).ceil() as u32
    }
    /// Paints a rolled-up web in the middle of its own small canvas.
    pub fn paint_ball(&self, pm: &mut Pixmap, ball: &Ball, s: f32) {
        pm.fill(Color::TRANSPARENT);
        let mid = v(pm.width() as f32, pm.height() as f32) * 0.5;
        let sheet = &mut Sheet { pm, origin: V::default() };
        let r = ball.r;
        if ball.flying {
            sheet.dot(mid + v(3.0, 5.0) * s, r, &solid([0, 0, 0], 0.18));
        }
        sheet.dot(mid, r + 1.2 * s, &solid([40, 42, 56], 0.85));
        sheet.dot(mid, r, &solid([206, 210, 224], 1.0));
        sheet.dot(mid + v(-0.25, -0.3) * r, r * 0.62, &solid([238, 241, 250], 1.0));
        // Windings: great circles seen from different sides, turning with the ball.
        for i in 0..7 {
            let tilt = i as f32 * 0.9 + ball.spin;
            let squash = ((i as f32 * 1.7).sin() * 0.8).abs().max(0.12);
            let loop_: Vec<V> = (0..=20)
                .map(|k| {
                    let a = k as f32 / 20.0 * std::f32::consts::TAU;
                    mid + v(a.cos() * r * 0.95, a.sin() * r * 0.95 * squash).rot(tilt)
                })
                .collect();
            sheet.line(&loop_, 0.8 * s, &solid([128, 134, 156], 0.75));
        }
        // A few loose ends.
        for i in 0..4 {
            let d = V::from_angle(ball.spin + i as f32 * 1.6);
            sheet.line(&[mid + d * r * 0.9, mid + d * (r * 1.25) + d.perp() * (r * 0.2)], 0.9 * s, &solid([226, 230, 242], 0.95));
        }
    }

    pub fn fly_canvas_px(s: f32) -> u32 {
        (52.0 * s).ceil() as u32
    }
    /// Paints the fly in the middle of its own small canvas.
    pub fn paint_fly(&self, pm: &mut Pixmap, fly: &Fly, s: f32) {
        pm.fill(Color::TRANSPARENT);
        let mid = pm.width() as f32 / 2.0;
        let flying = matches!(fly.flight, Flight::Buzzing | Flight::Leaving);
        let k = s * if flying { 1.15 } else { 1.0 };
        let tf = Transform::from_scale(k, k).post_rotate(fly.heading.to_degrees()).post_translate(mid, mid);
        let sheet = &mut Sheet { pm, origin: V::default() };
        if flying {
            sheet.dot(v(mid + 3.0 * s, mid + 9.0 * s), 4.5 * s, &solid([0, 0, 0], 0.16));
        }
        let part = &mut Part { sheet, tf, light: v(-0.55, -0.83).rot(-fly.heading) };
        if !flying {
            let mut legs = PathBuilder::new();
            for x in [-3.0, 0.0, 3.0] {
                for y in [-7.5f32, 7.5] {
                    legs.move_to(x, 0.0);
                    legs.line_to(x * 2.0, y);
                }
            }
            if let Some(path) = legs.finish() {
                part.sheet.pm.stroke_path(&path, &solid([30, 30, 36], 1.0), &round(0.9), tf, None);
            }
        }
        part.shaded(v(-3.5, 0.0), 6.0, 3.9, [30, 34, 44], [92, 118, 138]);
        part.shaded(v(3.4, 0.0), 3.4, 3.3, [30, 32, 40], [90, 96, 112]);
        let beat = if flying || fly.flight == Flight::Stuck { (fly.clock * 70.0).sin() } else { 0.0 };
        for side in [-1.0f32, 1.0] {
            let y = side * (4.6 + beat * 2.2);
            part.oval(v(-4.0, y), 6.6, 2.6 + beat.abs() * 1.1, &solid([226, 236, 250], if flying { 0.5 } else { 0.72 }));
            part.oval(v(6.0, side * 1.9), 1.7, 1.6, &solid([206, 44, 40], 1.0));
        }
    }

    /// Dragged behind on a thread: more disk than one spider should have to carry.
    fn sack(&self, sheet: &mut Sheet, mind: &Mind) {
        let b = &mind.body;
        let s = b.s;
        let lag = (b.clock * 3.0).sin() * 1.5;
        let at = b.pos - V::from_angle(b.abdomen) * (66.0 * s) + V::from_angle(b.abdomen).perp() * (lag * s);
        sheet.line(&[self.spinneret(mind), at], 1.6 * s, &solid([224, 226, 236], 0.95));
        sheet.dot(at + v(3.0, 6.0) * s, 20.0 * s, &solid([0, 0, 0], 0.2));
        sheet.dot(at, 19.0 * s, &solid([112, 82, 52], 1.0));
        sheet.dot(at + v(-3.0, -4.0) * s, 14.5 * s, &solid([158, 120, 78], 1.0));
        let neck = at + V::from_angle(b.abdomen) * (17.0 * s);
        sheet.dot(neck, 6.0 * s, &solid([112, 82, 52], 1.0));
        sheet.dot(neck, 3.4 * s, &solid(self.style.accent, 1.0));
    }
    /// Where silk leaves the spider.
    pub fn spinneret(&self, mind: &Mind) -> V {
        mind.body.pos - V::from_angle(mind.body.abdomen) * ((WAIST + (37.0 - WAIST) * self.style.belly) * mind.body.s)
    }

    /// A few lines of a page sliding by, fading out at both ends.
    fn page(&self, sheet: &mut Sheet, page: &Page, s: f32) {
        const HALF_TALL: f32 = 46.0;
        const GAP: f32 = 13.0;
        const WIDTHS: [f32; 7] = [88.0, 74.0, 92.0, 46.0, 84.0, 95.0, 62.0];
        let first = ((-HALF_TALL - page.offset / s) / GAP).ceil() as i32;
        for row in first..first + (2.0 * HALF_TALL / GAP) as i32 + 1 {
            let y = row as f32 * GAP + page.offset / s;
            let edge = 1.0 - (y.abs() / HALF_TALL).min(1.0);
            let alpha = (edge * 2.2).min(1.0) * page.shown.clamp(0.0, 1.0);
            let left = page.at + v(-48.0, y) * s;
            let right = left + v(WIDTHS[row.rem_euclid(7) as usize], 0.0) * s;
            sheet.line(&[left, right], 7.0 * s, &solid([20, 20, 26], alpha * 0.45));
            sheet.line(&[left, right], 4.4 * s, &solid(if row.rem_euclid(7) == 0 { self.style.accent } else { [236, 238, 244] }, alpha * 0.95));
        }
    }

    fn shadow(&self, sheet: &mut Sheet, mind: &Mind) {
        let b = &mind.body;
        if matches!(b.stance, Stance::Dangle | Stance::Carried) {
            return;
        }
        let drop = v(3.0, 5.0) * b.s + v(12.0, 30.0) * (b.altitude * b.s);
        let fade = 1.0 - b.altitude * 0.45;
        for i in 0..8 {
            let leg = &b.legs[i];
            let p = |q: V| q + drop * 0.7;
            sheet.line(&[p(b.hip(i)), p(b.hip(i).lerp(leg.foot, 0.5)), p(leg.foot)], 3.4 * b.s, &solid([0, 0, 0], 0.10 * fade));
        }
        let c = sheet.at(b.pos + drop + V::from_angle(b.heading) * (-6.0 * b.s));
        let r = 34.0 * b.s * (1.0 + b.altitude * 0.25);
        let stops = vec![GradientStop::new(0.0, rgba([0, 0, 0], 0.42 * fade)), GradientStop::new(0.45, rgba([0, 0, 0], 0.26 * fade)), GradientStop::new(1.0, rgba([0, 0, 0], 0.0))];
        if let Some(sh) = RadialGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(0.0, 0.0), r, stops, SpreadMode::Pad, Transform::identity()) {
            let mut p = solid([0, 0, 0], 1.0);
            p.shader = sh;
            let tf = Transform::from_scale(1.0, 0.62).post_rotate(b.heading.to_degrees()).post_translate(c.x, c.y);
            if let Some(path) = PathBuilder::from_circle(0.0, 0.0, r) {
                sheet.pm.fill_path(&path, &p, FillRule::Winding, tf, None);
            }
        }
    }

    fn spider(&self, sheet: &mut Sheet, mind: &Mind) {
        let b = &mind.body;
        let (look, coat) = (&self.style, self.style.coat());
        let zoom = 1.0 + b.altitude * 0.32 - b.crouch * 0.07;
        // Raising the body off the page is what makes a leap read as a leap.
        let raise = v(0.0, -20.0 * b.altitude * b.s);
        let dead = b.stance == Stance::Dead;
        if !dead {
            for i in [3, 7, 2, 6, 1, 5, 0, 4] {
                self.leg(sheet, mind, i, zoom, raise);
            }
        }
        let breath = (b.clock * if mind.mood == Mood::Asleep { 1.5 } else { 2.6 }).sin() * 0.025;
        let sway = if b.stance == Stance::Ground { (b.clock * 21.0).sin() * (b.vel.len() / (1400.0 * b.s)).min(0.06) } else { 0.0 };
        let c = sheet.at(b.pos + raise);
        let place = |angle: f32, k: f32| Transform::from_scale(b.s * k, b.s * k).post_rotate(angle.to_degrees()).post_translate(c.x, c.y);
        let sun = v(-0.55, -0.83);

        // Abdomen trails the head slightly, hinged at the waist.
        {
            let a = b.abdomen + sway + b.abdomen_wiggle;
            let part = &mut Part { sheet, tf: place(a, zoom * (1.0 + breath)), light: sun.rot(-a) };
            let c = v(-20.0 + b.crouch * 3.0, 0.0);
            part.grow(v(-WAIST, 0.0), look.belly);
            part.fur(c, v(18.0, 14.5), &self.abdomen_fur, look.fur, coat.soft, 0.75);
            part.shaded(c, 17.5, 14.0, coat.base, coat.belly_glow);
            part.fur(c, v(14.0, 11.0), &self.abdomen_fur, look.fur, coat.base, 0.35);
            if !dead {
                self.markings(part, c);
            }
        }
        let part = &mut Part { sheet, tf: place(b.heading, zoom), light: sun.rot(-b.heading) };
        if !dead {
            self.palps(part, b.clock, mind.mood);
        }
        let c = v(6.5 - b.crouch * 2.0, 0.0);
        part.fur(c, v(14.8, 13.2), &self.head_fur, look.fur, coat.soft, 0.75);
        part.shaded(c, 14.3, 12.8, coat.base, coat.head_glow);
        part.oval(c + v(-8.0, 0.0), 3.4, 7.5, &solid(look.trim, 0.16));
        if !dead {
            self.face(part, mind);
            return self.hat(part, 3.0 - b.crouch * 2.0);
        }
        // Belly up: crossed-out eyes, and the legs folded on top.
        for sgn in [-1.0f32, 1.0] {
            let eye = v(16.0, sgn * 5.0);
            part.oval(eye, 4.8, 4.6, &solid(mix(coat.soft, look.trim, 0.5), 1.0));
            let mut p = PathBuilder::new();
            for d in [-1.0f32, 1.0] {
                p.move_to(eye.x - 2.6, eye.y - 2.6 * d);
                p.line_to(eye.x + 2.6, eye.y + 2.6 * d);
            }
            if let Some(path) = p.finish() {
                part.sheet.pm.stroke_path(&path, &solid([14, 14, 18], 1.0), &round(1.5), part.tf, None);
            }
        }
        for i in [3, 7, 2, 6, 1, 5, 0, 4] {
            self.leg(sheet, mind, i, zoom, raise);
        }
    }

    fn markings(&self, part: &mut Part, c: V) {
        let (accent, trim) = (solid(self.style.accent, 1.0), solid(self.style.trim, 0.9));
        if self.style.pattern != Pattern::Plain {
            let mut band = PathBuilder::new();
            band.move_to(c.x + 8.0, c.y - 11.0);
            band.quad_to(c.x + 18.0, c.y, c.x + 8.0, c.y + 11.0);
            part.stroke(band, 2.6, &trim);
        }
        let mut b = PathBuilder::new();
        match self.style.pattern {
            // A heart-shaped saddle, point toward the spinnerets.
            Pattern::Heart => {
                b.move_to(c.x - 8.5, c.y);
                b.cubic_to(c.x - 1.0, c.y - 9.5, c.x + 9.0, c.y - 7.5, c.x + 4.0, c.y);
                b.cubic_to(c.x + 9.0, c.y + 7.5, c.x - 1.0, c.y + 9.5, c.x - 8.5, c.y);
                b.close();
            }
            Pattern::Hourglass => {
                b.move_to(c.x + 7.5, c.y - 6.0);
                b.quad_to(c.x + 3.0, c.y, c.x + 7.5, c.y + 6.0);
                b.quad_to(c.x + 1.0, c.y + 3.0, c.x - 1.0, c.y + 1.3);
                b.quad_to(c.x - 4.0, c.y + 3.0, c.x - 10.5, c.y + 6.0);
                b.quad_to(c.x - 6.0, c.y, c.x - 10.5, c.y - 6.0);
                b.quad_to(c.x - 4.0, c.y - 3.0, c.x - 1.0, c.y - 1.3);
                b.quad_to(c.x + 1.0, c.y - 3.0, c.x + 7.5, c.y - 6.0);
                b.close();
            }
            Pattern::Star => {
                for i in 0..10 {
                    let p = c + v(-2.0, 0.0) + V::from_angle(std::f32::consts::PI * (1.0 + i as f32 / 5.0)) * if i % 2 == 0 { 9.0 } else { 3.9 };
                    if i == 0 { b.move_to(p.x, p.y) } else { b.line_to(p.x, p.y) }
                }
                b.close();
            }
            Pattern::Spots => {
                for (x, y, r) in [(3.5, 0.0, 3.1), (-3.0, 6.0, 2.7), (-3.0, -6.0, 2.7), (-5.0, 0.0, 2.3), (-10.5, 4.0, 1.9), (-10.5, -4.0, 1.9)] {
                    b.push_circle(c.x + x, c.y + y, r);
                }
            }
            Pattern::Stripes | Pattern::Plain => {}
        }
        if let Some(path) = b.finish() {
            part.sheet.pm.fill_path(&path, &accent, FillRule::Winding, part.tf, None);
        }
        if self.style.pattern == Pattern::Stripes {
            for (x, half) in [(3.5, 11.0), (-3.5, 11.5), (-10.5, 8.5)] {
                let mut b = PathBuilder::new();
                b.move_to(c.x + x, c.y - half);
                b.quad_to(c.x + x + 4.0, c.y, c.x + x, c.y + half);
                part.stroke(b, 3.6, &accent);
            }
        }
        if self.style.pattern == Pattern::Heart {
            for y in [-7.0, 7.0] {
                part.oval(v(c.x - 9.0, c.y + y), 1.9, 1.5, &trim);
            }
        }
        part.oval(v(c.x - 17.5, 0.0), 2.2, 2.6, &solid(self.style.coat().soft, 1.0));
    }

    /// Seen from the front, so it looks its best while the spider is facing you. `at` is where its brim is.
    fn hat(&self, part: &mut Part, at: f32) {
        // Up is toward the abdomen, across is from side to side.
        let p = |up: f32, across: f32| v(at - up, across);
        let line = |pts: &[V]| {
            let mut b = PathBuilder::new();
            for (i, q) in pts.iter().enumerate() {
                if i == 0 { b.move_to(q.x, q.y) } else { b.line_to(q.x, q.y) }
            }
            b
        };
        let (accent, trim) = (self.style.accent, self.style.trim);
        let dark = |c: [u8; 3]| mix(c, [10, 8, 16], 0.45);
        match self.style.hat {
            Hat::None => {}
            Hat::TopHat => {
                let (felt, edge) = ([38, 36, 46], [132, 128, 150]);
                part.shape(&[p(0.0, -7.6), p(17.0, -8.8), p(17.0, 8.8), p(0.0, 7.6)], felt, edge);
                part.shape(&[p(1.4, -7.6), p(5.4, -7.9), p(5.4, 7.9), p(1.4, 7.6)], accent, accent);
                part.stroke(line(&[p(0.0, -12.0), p(0.0, 12.0)]), 5.0, &solid(edge, 1.0));
                part.stroke(line(&[p(0.0, -12.0), p(0.0, 12.0)]), 3.2, &solid(felt, 1.0));
            }
            Hat::Party => {
                part.shape(&[p(0.0, -8.5), p(21.0, 0.0), p(0.0, 8.5)], accent, dark(accent));
                part.stroke(line(&[p(4.5, -6.0), p(7.5, 5.0)]), 2.2, &solid(trim, 1.0));
                part.stroke(line(&[p(11.0, -3.8), p(13.0, 2.6)]), 2.2, &solid(trim, 1.0));
                part.oval(p(21.0, 0.0), 3.6, 3.6, &solid(dark(trim), 1.0));
                part.oval(p(21.0, 0.0), 2.9, 2.9, &solid(trim, 1.0));
            }
            Hat::Crown => {
                let gold = [255, 206, 74];
                part.shape(&[p(0.0, -8.5), p(12.0, -10.5), p(6.5, -5.0), p(14.0, 0.0), p(6.5, 5.0), p(12.0, 10.5), p(0.0, 8.5)], gold, [138, 92, 16]);
                for (up, across, r) in [(12.0, -10.5, 1.8), (14.0, 0.0, 2.1), (12.0, 10.5, 1.8)] {
                    part.oval(p(up, across), r, r, &solid([255, 240, 190], 1.0));
                }
                for across in [-5.0, 0.0, 5.0] {
                    part.oval(p(2.8, across), 1.5, 1.5, &solid(if across == 0.0 { accent } else { self.style.fangs }, 1.0));
                }
            }
            Hat::Santa => {
                let (red, wool) = ([214, 40, 48], [250, 248, 244]);
                part.shape(&[p(0.0, -8.8), p(9.0, -7.4), p(16.0, -2.0), p(17.0, 7.0), p(12.5, 11.5), p(10.5, 6.5), p(0.0, 8.8)], red, dark(red));
                part.oval(p(11.5, 12.5), 3.9, 3.9, &solid([176, 172, 180], 1.0));
                part.oval(p(11.5, 12.5), 3.2, 3.2, &solid(wool, 1.0));
                part.stroke(line(&[p(0.0, -9.0), p(0.0, 9.0)]), 6.4, &solid([176, 172, 180], 1.0));
                part.stroke(line(&[p(0.0, -9.0), p(0.0, 9.0)]), 5.0, &solid(wool, 1.0));
            }
            Hat::Bow => {
                for side in [-1.0f32, 1.0] {
                    part.shape(&[p(2.0, side * 0.5), p(8.0, side * 10.5), p(3.0, side * 12.0), p(-3.0, side * 10.0)], accent, dark(accent));
                }
                part.oval(p(2.0, 0.0), 3.5, 3.1, &solid(dark(accent), 1.0));
                part.oval(p(2.0, 0.0), 2.7, 2.3, &solid(mix(accent, [255, 255, 255], 0.25), 1.0));
            }
        }
    }

    fn palps(&self, part: &mut Part, clock: f32, mood: Mood) {
        let (soft, fangs) = (self.style.coat().soft, self.style.fangs);
        let pace = if mood == Mood::Asleep { 0.0 } else { 1.0 };
        for sgn in [-1.0f32, 1.0] {
            let w = ((clock * 7.0 + sgn).sin() * 1.6 + (clock * 2.3).sin()) * pace;
            let mut p = PathBuilder::new();
            p.move_to(17.0, sgn * 7.5);
            p.quad_to(25.5, sgn * 10.5, 26.5 + w, sgn * 4.6);
            if let Some(path) = p.finish() {
                part.sheet.pm.stroke_path(&path, &solid(soft, 1.0), &round(4.2), part.tf, None);
            }
            part.oval(v(26.5 + w, sgn * 4.4), 2.6, 2.4, &solid(self.style.trim, 1.0));
            part.oval(v(20.5, sgn * 2.9), 3.6, 2.7, &solid(fangs, 1.0));
            part.oval(v(21.3, sgn * 3.3), 1.6, 0.9, &solid(if fangs == JADE { [190, 255, 230] } else { mix(fangs, [255, 255, 255], 0.65) }, 0.8));
        }
    }

    fn face(&self, part: &mut Part, mind: &Mind) {
        let g = v(mind.gaze.x, mind.gaze.y);
        let lid = mind.eyelids;
        let (soft, trim, unscaled) = (self.style.coat().soft, self.style.trim, part.tf);
        let big = self.style.eyes;
        for sgn in [-1.0f32, 1.0] {
            part.oval(v(1.5, sgn * 9.6), 1.7, 1.7, &solid([10, 10, 14], 1.0));
            part.oval(v(9.5, sgn * 10.6), 2.7, 2.7, &solid([10, 10, 14], 1.0));
            part.oval(v(9.5, sgn * 10.6) + part.light * 1.0, 0.8, 0.8, &solid([255, 255, 255], 0.85));
            let eye = v(15.6, sgn * 4.9);
            // Larger ones also stand further apart.
            if big != 1.0 {
                part.tf = part.tf.pre_translate(0.0, eye.y * (big - 1.0) * 0.6);
                part.grow(eye, big);
            }
            part.oval(eye, 5.3, 5.0, &solid(mix(soft, trim, 0.35), 1.0));
            part.oval(eye, 4.6, 4.4, &solid([9, 9, 13], 1.0));
            let iris = eye + g * 1.1;
            part.oval(iris, 2.9, 2.9, &solid(mix([9, 9, 13], self.style.accent, 0.42), 1.0));
            part.oval(iris + g * 0.4, 1.9, 1.9, &solid([5, 5, 8], 1.0));
            part.oval(eye + part.light * 2.0 + g * 0.5, 1.35, 1.35, &solid([255, 255, 255], 0.96));
            part.oval(eye - part.light * 1.9 + g * 0.5, 0.65, 0.65, &solid([255, 255, 255], 0.6));
            if lid > 0.03 {
                part.oval(eye + v(-5.6 * (1.0 - lid), 0.0), 5.4 * (0.35 + 0.65 * lid), 5.2, &solid(soft, 1.0));
                if lid > 0.8 {
                    let mut p = PathBuilder::new();
                    p.move_to(eye.x + 0.6, eye.y - 3.4);
                    p.quad_to(eye.x + 3.4, eye.y, eye.x + 0.6, eye.y + 3.4);
                    if let Some(path) = p.finish() {
                        part.sheet.pm.stroke_path(&path, &solid([14, 14, 18], 1.0), &round(1.1), part.tf, None);
                    }
                }
            }
            part.tf = unscaled;
        }
    }

    fn leg(&self, sheet: &mut Sheet, mind: &Mind, i: usize, zoom: f32, raise: V) {
        let b = &mind.body;
        let s = b.s;
        let airborne = b.stance == Stance::Air;
        let hip = b.pos + (b.hip(i) - b.pos) * zoom + raise;
        let leg = &b.legs[i];
        let foot = if airborne { b.pos + (leg.foot - b.pos) * zoom + raise } else { leg.foot + v(0.0, -5.0 * leg.lift * s) };
        let span = foot - hip;
        let full = if i % 4 == 0 { 50.0 } else { 46.0 } * s;
        let slack = (full * full - span.len().min(full) * span.len().min(full)).sqrt() * 0.36;
        // Front knees bow forward, back knees bow backward.
        let bow = if i % 4 < 2 { -side(i) } else { side(i) };
        let out = span.norm_or(v(1.0, 0.0)).perp() * (bow * slack * if i % 4 == 0 { -0.55 } else { 1.0 } + side(i) * leg.elbow * s);
        let knee = hip + span * 0.36 + out + v(0.0, -2.0 * s);
        let ankle = hip + span * 0.74 + out * 0.55;
        let (look, coat) = (&self.style, self.style.coat());
        let stout = if i % 4 == 0 { 1.3 } else { 1.0 } * look.legs;
        let rim = solid(coat.rim, 1.0);
        let ink = solid(look.body, 1.0);
        for (a, c, w) in [(hip, knee, 6.6), (knee, ankle, 5.0), (ankle, foot, 3.2)] {
            sheet.line(&[a, c], w * stout * s, &rim);
        }
        for (a, c, w) in [(hip, knee, 4.6), (knee, ankle, 3.2), (ankle, foot, 1.6)] {
            sheet.line(&[a, c], w * stout * s, &ink);
        }
        sheet.line(&[knee.lerp(ankle, 0.42), knee.lerp(ankle, 0.62)], 4.7 * stout * s, &solid(look.trim, 0.95));
        sheet.line(&[ankle.lerp(foot, 0.36), ankle.lerp(foot, 0.52)], 3.0 * stout * s, &solid(look.accent, 1.0));
        sheet.dot(foot, 2.0 * stout * s, &solid(if leg.hand.is_some() { look.trim } else { look.body }, 1.0));
    }

    fn effect(&self, sheet: &mut Sheet, e: &Effect, s: f32) {
        let t = (e.age / e.life).clamp(0.0, 1.0);
        let out = 1.0 - (1.0 - t).powi(3);
        let fade = 1.0 - t;
        match &e.fx {
            Fx::Ripple { at, button } => {
                let c = if *button == Button::Left { self.style.accent } else { JADE };
                sheet.ring(*at, (4.0 + 24.0 * out) * s, 5.0 * fade * s + 0.6, &solid([20, 20, 26], fade * 0.35));
                sheet.ring(*at, (4.0 + 24.0 * out) * s, 3.2 * fade * s + 0.4, &solid(c, fade));
                sheet.dot(*at, 5.0 * fade * s, &solid(c, fade * 0.8));
            }
            Fx::Halt { at } => {
                // Short strokes all around where its legs met.
                for i in 0..8 {
                    let d = V::from_angle((i as f32 + 0.5) * std::f32::consts::FRAC_PI_4);
                    let (from, to) = (*at + d * ((20.0 + 8.0 * out) * s), *at + d * ((25.0 + 14.0 * out) * s));
                    sheet.line(&[from, to], 4.6 * s, &solid([20, 20, 26], fade * 0.3));
                    sheet.line(&[from, to], 2.6 * s, &solid([240, 72, 72], (fade * 1.6).min(1.0)));
                }
            }
            Fx::Here { at } => {
                for (from, to) in [(6.0, 26.0), (2.0, 15.0)] {
                    let r = (from + (to - from) * out) * s;
                    sheet.ring(*at, r, 5.0 * fade * s + 0.6, &solid([20, 20, 26], fade * 0.35));
                    sheet.ring(*at, r, 3.0 * fade * s + 0.4, &solid([255, 200, 60], fade));
                }
            }
            Fx::Squiggle { at } => {
                // Starts under its foot and runs out to both sides.
                let long = 22.0 * out * s;
                let pts: Vec<V> = (0..=16).map(|i| i as f32 / 8.0 - 1.0).map(|x| *at + v(x * long, (x * 12.0).sin() * 2.6 * s)).collect();
                sheet.line(&pts, 4.4 * s, &solid([20, 20, 26], fade * 0.3));
                sheet.line(&pts, 2.4 * s, &solid([240, 72, 72], (fade * 1.6).min(1.0)));
            }
            Fx::Dust { at } => {
                for i in 0..10 {
                    let d = V::from_angle(i as f32 * 0.628 + 0.2);
                    sheet.dot(*at + d * ((26.0 + 30.0 * out) * s), (1.2 + 2.6 * fade) * s, &solid([170, 168, 180], fade * 0.55));
                }
            }
            Fx::Chevron { at, down } => {
                let d = if *down { 1.0 } else { -1.0 };
                for k in 0..2 {
                    let c = *at + v(0.0, d * (10.0 + 24.0 * out + k as f32 * 8.0)) * s;
                    let pts = [c + v(-8.0, -5.0 * d) * s, c, c + v(8.0, -5.0 * d) * s];
                    sheet.line(&pts, 5.0 * s, &solid([20, 20, 26], fade * 0.4));
                    sheet.line(&pts, 3.0 * s, &solid(self.style.accent, fade));
                }
            }
            Fx::Keycap { from, drift, label } => {
                let c = *from + *drift * out + v(0.0, 16.0 * t * t * s);
                let px = 11.0 * s;
                let w = (self.text_width(label, px) + 9.0 * s).max(16.0 * s);
                let size = v(w, 16.0 * s);
                let min = c - size * 0.5;
                let a = (fade * 2.2).min(1.0);
                sheet.round_rect(min + v(0.0, 2.2 * s), size, 4.0 * s, &solid([70, 66, 80], a), None);
                sheet.round_rect(min, size, 4.0 * s, &solid([250, 247, 240], a), Some((&solid([70, 66, 80], a), 0.9 * s)));
                self.text(sheet, label, v(c.x - self.text_width(label, px) / 2.0, c.y + 3.9 * s), px, INK, a);
            }
            Fx::Heart { at } => {
                let c = sheet.at(*at + v((t * 7.0).sin() * 4.0, -34.0 * out) * s);
                let k = s * (0.7 + 0.5 * out);
                let mut p = PathBuilder::new();
                p.move_to(0.0, 6.0);
                p.cubic_to(-12.0, -2.0, -6.0, -11.0, 0.0, -4.0);
                p.cubic_to(6.0, -11.0, 12.0, -2.0, 0.0, 6.0);
                if let Some(path) = p.finish() {
                    let tf = Transform::from_scale(k, k).post_translate(c.x, c.y);
                    sheet.pm.fill_path(&path, &solid([255, 92, 122], (fade * 2.0).min(1.0)), FillRule::Winding, tf, None);
                }
            }
            Fx::Sweat { at, drift } => {
                let c = *at + *drift * out + v(0.0, 26.0 * t * t * s);
                sheet.dot(c, 2.9 * s, &solid([40, 110, 170], (fade * 2.0).min(0.9)));
                sheet.dot(c, 2.1 * s, &solid([140, 214, 255], (fade * 2.0).min(1.0)));
            }
            Fx::Star { at, phase } => {
                let a = e.age * 5.0 + phase;
                let c = *at + v(a.cos() * 30.0, a.sin() * 11.0 - 24.0) * s;
                let pts: Vec<V> = (0..=10).map(|i| c + V::from_angle(i as f32 * 0.6283 - 1.57) * (if i % 2 == 0 { 6.5 } else { 2.8 } * s)).collect();
                let mut p = PathBuilder::new();
                for (i, q) in pts.iter().enumerate() {
                    let q = sheet.at(*q);
                    if i == 0 { p.move_to(q.x, q.y) } else { p.line_to(q.x, q.y) }
                }
                if let Some(path) = p.finish() {
                    let shown = (fade * 3.0).min(1.0);
                    sheet.pm.fill_path(&path, &solid([255, 214, 74], shown), FillRule::Winding, Transform::identity(), None);
                    sheet.pm.stroke_path(&path, &solid([120, 84, 16], shown), &round(0.9 * s), Transform::identity(), None);
                }
            }
            Fx::Thought { at } => {
                let shown = (t * 6.0).min(1.0) * (fade * 3.0).min(1.0);
                for i in 0..3 {
                    let bob = ((e.age * 7.0 - i as f32 * 0.9).sin()).max(0.0) * 4.0;
                    let c = *at + v((i as f32 - 1.0) * 10.0, -8.0 - bob) * s;
                    sheet.dot(c, 3.9 * s, &solid([40, 38, 50], shown * 0.8));
                    sheet.dot(c, 2.9 * s, &solid([250, 247, 240], shown));
                }
            }
            Fx::Confetti { at, fling, hue } => {
                let c = *at + *fling * out + v((e.age * 6.0 + *hue as f32).sin() * 5.0, 95.0 * t * t) * s;
                let paint = [self.style.accent, JADE, [255, 214, 74], [255, 92, 122], [120, 170, 255]][*hue as usize % 5];
                let d = V::from_angle(e.age * 9.0 + *hue as f32) * (3.6 * s);
                sheet.line(&[c - d, c + d], 3.0 * s, &solid(paint, (fade * 2.5).min(1.0)));
            }
            Fx::Crumb { at, fling } => sheet.dot(*at + *fling * out, 1.5 * s, &solid([60, 66, 80], fade)),
            Fx::Zzz { at } => {
                let c = *at + v(14.0 * t + (t * 6.0).sin() * 4.0, -44.0 * t) * s;
                let k = (4.0 + 4.0 * t) * s;
                let pts = [c + v(-k, -k), c + v(k, -k), c + v(-k, k), c + v(k, k)];
                let a = (t * 5.0).min(1.0) * (fade * 2.0).min(1.0);
                sheet.line(&pts, 4.4 * s, &solid([30, 30, 40], a * 0.5));
                sheet.line(&pts, 2.4 * s, &solid([214, 222, 255], a));
            }
        }
    }

    fn speech(&self, sheet: &mut Sheet, mind: &Mind, text: &str, alpha: f32, screen: Rect) {
        let s = mind.body.s;
        let px = 13.0 * s;
        let lines = self.wrap(text, px, 210.0 * s, 4);
        if lines.is_empty() || self.font.is_none() {
            return;
        }
        let widest = lines.iter().map(|l| self.text_width(l, px)).fold(0.0, f32::max);
        let size = v(widest + 22.0 * s, lines.len() as f32 * px * 1.3 + 13.0 * s);
        let p = mind.body.pos;
        // Keep out of the way of whatever the front feet are touching.
        let facing_up = mind.body.heading.sin() < 0.15;
        let above = (!facing_up && p.y - size.y - 80.0 * s > screen.min.y) || p.y + size.y + 80.0 * s > screen.max.y;
        let y = if above { p.y - 62.0 * s - size.y } else { p.y + 62.0 * s };
        let room = (HALF - 4.0) * s;
        let x = (p.x - size.x / 2.0).clamp((screen.min.x + 6.0).max(p.x - room), (screen.max.x - 6.0 - size.x).min(p.x + room - size.x).max(p.x - room));
        let paper = solid([255, 252, 245], alpha);
        let edge = solid([50, 47, 58], alpha);
        sheet.round_rect(v(x, y), size, 9.0 * s, &paper, Some((&edge, 1.8 * s)));
        let (base, dir) = if above { (y + size.y, 1.0) } else { (y, -1.0) };
        let tail = [v(p.x - 7.0 * s, base), v(p.x, base + 10.0 * dir * s), v(p.x + 7.0 * s, base)];
        let mut b = PathBuilder::new();
        for (i, q) in tail.iter().enumerate() {
            let q = sheet.at(*q - v(0.0, dir * 1.2 * s));
            if i == 0 { b.move_to(q.x, q.y) } else { b.line_to(q.x, q.y) }
        }
        if let Some(path) = b.finish() {
            sheet.pm.fill_path(&path, &paper, FillRule::Winding, Transform::identity(), None);
        }
        sheet.line(&tail, 1.8 * s, &edge);
        for (i, l) in lines.iter().enumerate() {
            let at = v(x + 11.0 * s, y + 6.0 * s + px * (1.0 + 1.3 * i as f32));
            self.text(sheet, l, at, px, [40, 37, 46], alpha);
        }
    }

    fn text_width(&self, t: &str, px: f32) -> f32 {
        self.font.as_ref().map_or(0.0, |f| t.chars().map(|c| f.metrics(c, px).advance_width).sum())
    }
    fn wrap(&self, text: &str, px: f32, max: f32, max_lines: usize) -> Vec<String> {
        let mut lines: Vec<String> = vec![];
        for word in text.split_whitespace() {
            let mut word = word.to_string();
            while self.text_width(&word, px) > max {
                word.pop();
            }
            match lines.last_mut() {
                Some(l) if self.text_width(&format!("{l} {word}"), px) <= max => *l = format!("{l} {word}"),
                _ => lines.push(word),
            }
        }
        if lines.len() > max_lines {
            lines.truncate(max_lines);
            lines[max_lines - 1].push('…');
        }
        lines
    }
    /// Draws `t` with its baseline starting at `at`.
    fn text(&self, sheet: &mut Sheet, t: &str, at: V, px: f32, color: [u8; 3], alpha: f32) {
        let Some(font) = &self.font else { return };
        let mut pen = sheet.at(at);
        let (w, h) = (sheet.pm.width() as i32, sheet.pm.height() as i32);
        for ch in t.chars() {
            let (m, cover) = font.rasterize(ch, px);
            let (ox, oy) = ((pen.x + m.xmin as f32).round() as i32, (pen.y - (m.height as i32 + m.ymin) as f32).round() as i32);
            let data = sheet.pm.data_mut();
            for (i, &c) in cover.iter().enumerate() {
                let (x, y) = (ox + (i % m.width) as i32, oy + (i / m.width) as i32);
                if c == 0 || x < 0 || y < 0 || x >= w || y >= h {
                    continue;
                }
                let a = c as f32 / 255.0 * alpha;
                let o = ((y * w + x) * 4) as usize;
                for k in 0..4 {
                    let src = if k < 3 { color[k] as f32 } else { 255.0 };
                    data[o + k] = (src * a + data[o + k] as f32 * (1.0 - a)).round() as u8;
                }
            }
            pen.x += m.advance_width;
        }
    }
}
