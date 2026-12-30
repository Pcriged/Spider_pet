//! Renders the spider to PNGs without Windows, to judge how it looks and moves.
use spider_core::{draw::Painter, mind::*, vec2::*};
use tiny_skia::*;

fn run(name: &str, acts: Vec<Act>, start: f32, every: f32, frames: usize, cols: usize) {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1600.0, 900.0) };
    let s = 1.6;
    let mut m = Mind::new(area, s, 5);
    for _ in 0..600 { m.tick(1.0 / 60.0, Senses { pointer: v(700.0, 200.0), human: false, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None }); }
    for a in acts { m.push(a); }
    let font = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok();
    let p = Painter::new([255, 138, 61], font);
    let n = Painter::canvas_px(s);
    let mut sheet = Pixmap::new(n * cols as u32, n * frames.div_ceil(cols) as u32).unwrap();
    let mut pm = Pixmap::new(n, n).unwrap();
    let mut t = 0.0; let mut shot = 0;
    while shot < frames {
        m.tick(1.0 / 60.0, Senses { pointer: v(700.0, 200.0), human: false, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
        t += 1.0 / 60.0;
        if t >= start + every * shot as f32 {
            p.paint(&mut pm, &m, area);
            let (x, y) = ((shot % cols) as u32 * n, (shot / cols) as u32 * n);
            let c = if (shot % cols + shot / cols) % 2 == 0 { Color::from_rgba8(236, 238, 242, 255) } else { Color::from_rgba8(38, 42, 54, 255) };
            let mut bg = Paint::default(); bg.set_color(c);
            sheet.fill_rect(tiny_skia::Rect::from_xywh(x as f32, y as f32, n as f32, n as f32).unwrap(), &bg, Transform::identity(), None);
            sheet.draw_pixmap(x as i32, y as i32, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            shot += 1;
        }
    }
    sheet.save_png(format!("/tmp/{name}.png")).unwrap();
}

fn main() {
    scrolling();
    between_windows();
    cleaning();
    message("SOME PIG", "pig", false);
    message("Merry Christmas, Ethan! Back at 5:30?", "long", true);
    tricks();
    point_story();
    hunt_story();
    web_story();
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(2560.0, 1600.0) };
    for s in [1.0, 2.0] {
        let m = Mind::new(area, s, 5);
        let p = Painter::new([255, 138, 61], None);
        let mut pm = Pixmap::new(Painter::canvas_px(s), Painter::canvas_px(s)).unwrap();
        let t = std::time::Instant::now();
        for _ in 0..100 { p.paint(&mut pm, &m, area); }
        println!("paint at scale {s}: {:?} per frame", t.elapsed() / 100);
    }
    run("walk", vec![Act::Goto(v(1100.0, 700.0))], 0.02, 0.07, 8, 4);
    run("leap", vec![Act::Click { at: v(300.0, 250.0), times: 1, button: Button::Left }], 0.08, 0.1, 8, 4);
    run("talk", vec![Act::Say { text: "Saving your document now".into(), secs: 9.0 }, Act::Goto(v(1200.0, 500.0)), Act::Type { at: None, text: "hello world".into(), secs: 1.5 }], 1.2, 0.12, 4, 4);
}

#[allow(dead_code)]
fn still(m: &Mind, p: &Painter, light: bool, name: &str) {
    let web = m.web.as_ref().unwrap();
    let mut out = Pixmap::new(web.size.x as u32, web.size.y as u32).unwrap();
    out.fill(if light { Color::from_rgba8(240, 242, 245, 255) } else { Color::from_rgba8(24, 24, 38, 255) });
    let mut layer = Pixmap::new(out.width(), out.height()).unwrap();
    let t = std::time::Instant::now();
    p.paint_web(&mut layer, web, (m.doing() == "weave").then(|| p.spinneret(m)), m.body.s);
    println!("{name}: web painted in {:?}, {} threads", t.elapsed(), web.threads_left());
    out.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let n = Painter::canvas_px(m.body.s);
    let mut skin = Pixmap::new(n, n).unwrap();
    p.paint(&mut skin, m, m.work_area);
    let o = Painter::origin(m) - web.min;
    out.draw_pixmap(o.x as i32, o.y as i32, skin.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    out.save_png(format!("/tmp/web_{name}.png")).unwrap();
}

fn web_story() {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let p = Painter::new([255, 138, 61], std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok());
    let mut m = Mind::new(area, 1.25, 5);
    m.weave_after = Some(10.0);
    let mut secs = 0.0;
    let mut go = |m: &mut Mind, frames: usize, untouched: f32, path: &dyn Fn(f32) -> V| {
        for i in 0..frames {
            m.tick(1.0 / 60.0, Senses { pointer: path(i as f32 / frames as f32), human: true, untouched, away: untouched, fullscreen: false, ledge: None });
            secs += 1.0 / 60.0;
        }
        secs
    };
    let away = |_: f32| v(300.0, 900.0);
    while m.doing() != "weave" { go(&mut m, 1, 20.0, &away); }
    let start = go(&mut m, 1, 20.0, &away);
    go(&mut m, 60 * 9, 20.0, &away);
    still(&m, &p, false, "1_radii");
    go(&mut m, 60 * 14, 20.0, &away);
    still(&m, &p, true, "2_spiral");
    while !m.web.as_ref().unwrap().intact() { go(&mut m, 1, 20.0, &away); }
    println!("woven in {:.0}s", go(&mut m, 1, 20.0, &away) - start);
    go(&mut m, 60 * 3, 20.0, &away);
    still(&m, &p, false, "3_done");
    let hub = m.web.as_ref().unwrap().hub;
    go(&mut m, 14, 0.0, &|t| hub + v(-420.0 + 640.0 * t, 260.0 - 330.0 * t));
    still(&m, &p, false, "4_swipe");
    go(&mut m, 30, 0.0, &|_| hub + v(220.0, -70.0));
    still(&m, &p, false, "5_falling");
    go(&mut m, 60 * 5, 0.0, &|_| hub + v(220.0, -70.0));
    still(&m, &p, true, "6_tatters");
}

fn hunt_story() {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let s = 1.6;
    let p = Painter::new([255, 138, 61], std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok());
    let mut m = Mind::new(area, s, 5);
    let prey = v(1000.0, 700.0);
    let step = |m: &mut Mind| m.tick(1.0 / 60.0, Senses { pointer: prey, human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
    for _ in 0..500 { step(&mut m); }
    m.hunt.on = true;
    let n = Painter::canvas_px(s);
    let mut sheet = Pixmap::new(n * 6, n).unwrap();
    let mut pm = Pixmap::new(n, n).unwrap();
    let mut shot = 0;
    let mut wait = 0;
    let mut wiggles = 0;
    while shot < 6 {
        step(&mut m);
        wait -= 1;
        if m.body.abdomen_wiggle != 0.0 { wiggles += 1; }
        let ready = match shot { 0 => m.doing() == "stalk" && m.body.vel.len() > 60.0, 1 => wait < 0, 2 => wiggles > 10 && m.body.abdomen_wiggle > 0.12, 3 => m.body.abdomen_wiggle < -0.12, 4 => m.body.altitude > 0.8, _ => m.hunt.content() && m.body.altitude == 0.0 && wait < 0 };
        if !ready { continue; }
        wait = 22;
        p.paint(&mut pm, &m, area);
        let mut bg = Paint::default();
        bg.set_color(if shot % 2 == 0 { Color::from_rgba8(236, 238, 242, 255) } else { Color::from_rgba8(38, 42, 54, 255) });
        sheet.fill_rect(tiny_skia::Rect::from_xywh((shot * n) as f32, 0.0, n as f32, n as f32).unwrap(), &bg, Transform::identity(), None);
        sheet.draw_pixmap((shot * n) as i32, 0, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        shot += 1;
    }
    sheet.save_png("/tmp/hunt.png").unwrap();
}

fn point_story() {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let p = Painter::new([255, 138, 61], std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok());
    let mut m = Mind::new(area, 1.25, 5);
    m.call_after = Some(20.0);
    let step = |m: &mut Mind, away: f32| m.tick(1.0 / 60.0, Senses { pointer: v(300.0, 900.0), human: true, untouched: 0.0, away, fullscreen: false, ledge: None });
    for _ in 0..400 { step(&mut m, 0.0); }
    let target = spider_core::mind::Rect { min: v(735.0, 395.0), max: v(1185.0, 640.0) };
    m.point_at(target, "Needs your OK to continue".into());
    for _ in 0..240 { step(&mut m, 5.0); }
    println!("person around: {} web {}", m.doing(), m.web.is_some());
    let mut secs = 0.0;
    while !m.web.as_ref().is_some_and(|w| w.woven()) { step(&mut m, 30.0); secs += 1.0 / 60.0; }
    println!("pointing web woven in {secs:.0}s");
    for _ in 0..150 { step(&mut m, 40.0); }
    let web = m.web.as_ref().unwrap();
    let mut out = Pixmap::new(1920, 1200).unwrap();
    out.fill(Color::from_rgba8(30, 34, 58, 255));
    let mut fill = |r: spider_core::mind::Rect, c: [u8; 3]| {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(c[0], c[1], c[2], 255));
        out.fill_rect(tiny_skia::Rect::from_ltrb(r.min.x, r.min.y, r.max.x, r.max.y).unwrap(), &paint, Transform::identity(), None);
    };
    fill(spider_core::mind::Rect { min: v(150.0, 120.0), max: v(1100.0, 900.0) }, [236, 238, 242]);
    fill(target, [250, 250, 252]);
    fill(spider_core::mind::Rect { min: v(735.0, 395.0), max: v(1185.0, 430.0) }, [205, 212, 226]);
    fill(spider_core::mind::Rect { min: v(960.0, 580.0), max: v(1060.0, 615.0) }, [70, 110, 220]);
    let mut layer = Pixmap::new(web.size.x as u32, web.size.y as u32).unwrap();
    let t = std::time::Instant::now();
    p.paint_web(&mut layer, web, None, 1.25);
    println!("full-screen web painted in {:?}, {} threads", t.elapsed(), web.threads_left());
    out.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let n = Painter::canvas_px(1.25);
    let mut skin = Pixmap::new(n, n).unwrap();
    p.paint(&mut skin, &m, area);
    let o = Painter::origin(&m);
    out.draw_pixmap(o.x as i32, o.y as i32, skin.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    out.save_png("/tmp/point.png").unwrap();
}

fn tricks() {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let font = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok();
    let (s, n) = (1.5, Painter::canvas_px(1.5));
    let mut sheet = Pixmap::new(n * 4, n * 2).unwrap();
    let sense = |ledge| Senses { pointer: v(300.0, 300.0), human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge };
    let mut cell = 0;
    let mut shoot = |m: &Mind, accent: [u8; 3]| {
        let p = Painter::new(accent, font.clone());
        let mut layer = Pixmap::new(n, n).unwrap();
        let (x, y) = ((cell % 4 * n) as i32, (cell / 4 * n) as i32);
        let mut bg = Paint::default();
        bg.set_color(if (cell + cell / 4) % 2 == 0 { Color::from_rgba8(236, 238, 242, 255) } else { Color::from_rgba8(38, 42, 54, 255) });
        sheet.fill_rect(tiny_skia::Rect::from_xywh(x as f32, y as f32, n as f32, n as f32).unwrap(), &bg, Transform::identity(), None);
        if let Some(web) = &m.web {
            let mut w = Pixmap::new(web.size.x as u32, web.size.y as u32).unwrap();
            p.paint_web(&mut w, web, None, s);
            let o = web.min - web.hub + v(n as f32 / 2.0, n as f32 / 2.0);
            sheet.draw_pixmap(x + o.x as i32, y + o.y as i32, w.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        } else {
            p.paint(&mut layer, m, area);
            sheet.draw_pixmap(x, y, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        if let Some(fly) = &m.fly {
            let k = 3.0;
            let mut f = Pixmap::new(Painter::fly_canvas_px(k), Painter::fly_canvas_px(k)).unwrap();
            p.paint_fly(&mut f, fly, k);
            sheet.draw_pixmap(x + 20, y + 20, f.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        cell += 1;
    };
    let fresh = || { let mut m = Mind::new(area, s, 21); for _ in 0..400 { m.tick(1.0 / 60.0, sense(None)); } m };
    let go = |m: &mut Mind, secs: f32| for _ in 0..(secs * 60.0) as i32 { m.tick(1.0 / 60.0, sense(None)); };
    let orange = [255, 138, 61];
    let mut m = fresh();
    m.progress(Some("cargo build".into()), Some(0.62), None, 99.0);
    go(&mut m, 25.0);
    shoot(&m, orange);
    let mut m = fresh();
    m.progress(Some("cargo build".into()), None, Some(false), 99.0);
    go(&mut m, 1.0);
    shoot(&m, orange);
    let mut m = fresh();
    m.health = Health { hot: true, tired: false, loaded: true };
    go(&mut m, 2.0);
    shoot(&m, orange);
    let mut m = fresh();
    m.name = Some("Rusty_Game_engine".into());
    m.agent_works(String::new());
    go(&mut m, 3.3);
    shoot(&m, [90, 176, 255]);
    let mut m = fresh();
    m.push(Act::Remind { text: "Order more batteries".into(), secs: 30.0 });
    go(&mut m, 6.0);
    shoot(&m, orange);
    let mut m = fresh();
    m.push(Act::Fall);
    go(&mut m, 0.7);
    shoot(&m, orange);
    let mut m = fresh();
    m.push(Act::Kick { target: spider_core::mind::Rect { min: v(1500.0, 900.0), max: v(1900.0, 1040.0) } });
    let mut kicked = false;
    while !kicked { go(&mut m, 0.017); kicked = m.kicked; }
    go(&mut m, 0.05);
    shoot(&m, orange);
    let mut m = fresh();
    m.progress(Some("x".into()), None, None, 1.0);
    m.end_job();
    m.release_fly();
    while m.doing() != "catch_fly" || m.fly.is_some() { go(&mut m, 0.017); if m.fly.is_none() && m.doing() != "catch_fly" { m.release_fly(); } }
    go(&mut m, 0.7);
    m.release_fly();
    shoot(&m, orange);
    sheet.save_png("/tmp/tricks.png").unwrap();
}

fn message(text: &str, name: &str, light: bool) {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let p = Painter::new([255, 138, 61], std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok());
    let mut m = Mind::new(area, 1.25, 5);
    let step = |m: &mut Mind| m.tick(1.0 / 60.0, Senses { pointer: v(960.0, 500.0), human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
    for _ in 0..400 { step(&mut m); }
    m.write(text.into(), None, 1.0);
    let mut frames = 0;
    while !m.web.as_ref().is_some_and(|w| w.woven()) && frames < 9000 { step(&mut m); frames += 1; }
    let web = m.web.as_ref().unwrap();
    let mut layer = Pixmap::new(web.size.x as u32, web.size.y as u32).unwrap();
    let t = std::time::Instant::now();
    p.paint_web(&mut layer, web, None, 1.25);
    println!("{name}: woven in {}s, {} threads, painted in {:?}", frames / 60, web.threads_left(), t.elapsed());
    for _ in 0..60 { step(&mut m); }
    let mut out = Pixmap::new(1920, 1140).unwrap();
    out.fill(if light { Color::from_rgba8(240, 242, 246, 255) } else { Color::from_rgba8(22, 26, 40, 255) });
    out.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let n = Painter::canvas_px(1.25);
    let mut skin = Pixmap::new(n, n).unwrap();
    p.paint(&mut skin, &m, area);
    let o = Painter::origin(&m);
    out.draw_pixmap(o.x as i32, o.y as i32, skin.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    out.save_png(format!("/tmp/msg_{name}.png")).unwrap();
}

fn cleaning() {
    let area = spider_core::mind::Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let p = Painter::new([255, 138, 61], std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok());
    let mut m = Mind::new(area, 1.25, 5);
    let step = |m: &mut Mind, at: V| m.tick(1.0 / 60.0, Senses { pointer: at, human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
    let far = v(20.0, 1100.0);
    for _ in 0..400 { step(&mut m, far); }
    m.write("SOME PIG".into(), None, 6.0);
    while !m.web.as_ref().is_some_and(|w| w.woven()) { step(&mut m, far); }
    let mut sheet = Pixmap::new(1920, 1140 * 2 / 2).unwrap();
    let mut cell = 0;
    let mut shoot = |m: &Mind| {
        let mut out = Pixmap::new(1920, 1140).unwrap();
        out.fill(Color::from_rgba8(22, 26, 40, 255));
        if let Some(web) = &m.web {
            let mut layer = Pixmap::new(web.size.x as u32, web.size.y as u32).unwrap();
            p.paint_web(&mut layer, web, None, 1.25);
            out.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        let n = Painter::canvas_px(1.25);
        let mut skin = Pixmap::new(n, n).unwrap();
        p.paint(&mut skin, m, area);
        let o = Painter::origin(m);
        out.draw_pixmap(o.x as i32, o.y as i32, skin.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        if let Some(ball) = &m.ball {
            let k = Painter::ball_canvas_px(1.25);
            let mut b = Pixmap::new(k, k).unwrap();
            p.paint_ball(&mut b, ball, 1.25);
            out.draw_pixmap((ball.pos.x - k as f32 / 2.0) as i32, (ball.pos.y - k as f32 / 2.0) as i32, b.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        let (x, y) = ((cell % 3) as f32 * 640.0, (cell / 3) as f32 * 380.0);
        sheet.draw_pixmap(0, 0, out.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, Transform::from_scale(1.0 / 3.0, 1.0 / 3.0).post_translate(x, y), None);
        cell += 1;
    };
    // Cut two anchors, then the rest hangs.
    for i in 0..30 { step(&mut m, v(200.0 + i as f32 * 14.0, 60.0)); }
    for _ in 0..90 { step(&mut m, v(620.0, 60.0)); }
    shoot(&m);
    for i in 0..30 { step(&mut m, v(620.0 + i as f32 * 42.0, 60.0 + i as f32 * 12.0)); }
    for _ in 0..90 { step(&mut m, v(1880.0, 420.0)); }
    shoot(&m);
    m.tidy();
    while m.ball.is_none() { step(&mut m, far); }
    for _ in 0..50 { step(&mut m, far); }
    shoot(&m);
    for _ in 0..45 { step(&mut m, far); }
    shoot(&m);
    while !m.ball.as_ref().is_some_and(|b| b.flying) { step(&mut m, far); }
    shoot(&m);
    for _ in 0..32 { step(&mut m, far); }
    shoot(&m);
    sheet.save_png("/tmp/clean.png").unwrap();
}

fn between_windows() {
    use spider_core::{scenery::Window, web::Web};
    type R = spider_core::mind::Rect;
    let area = R { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
    let p = Painter::new([255, 138, 61], None);
    let win = |id: isize, x: f32, y: f32, w: f32, h: f32| Window { id, frame: R { min: v(x, y), max: v(x + w, y + h) }, filled: false, covered: false, buttons: V::default() };
    let desk = vec![win(1, 1120.0, 420.0, 640.0, 560.0), win(2, 180.0, 180.0, 620.0, 640.0)];
    let mut sheet = Pixmap::new(1920, 1140).unwrap();
    let mut shoot = |cell: u32, windows: &[Window], web: &Web| {
        let mut out = Pixmap::new(1920, 1140).unwrap();
        out.fill(Color::from_rgba8(26, 32, 58, 255));
        for w in windows.iter().rev() {
            for (r, c) in [(w.frame, [236u8, 238, 242]), (R { min: w.frame.min, max: v(w.frame.max.x, w.frame.min.y + 36.0) }, [186, 196, 216])] {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(c[0], c[1], c[2], 255));
                out.fill_rect(tiny_skia::Rect::from_ltrb(r.min.x, r.min.y, r.max.x, r.max.y).unwrap(), &paint, Transform::identity(), None);
            }
        }
        let mut layer = Pixmap::new(web.size.x.ceil() as u32, web.size.y.ceil() as u32).unwrap();
        p.paint_web(&mut layer, web, None, 1.25);
        out.draw_pixmap(web.min.x as i32, web.min.y as i32, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        sheet.draw_pixmap(0, 0, out.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, Transform::from_scale(1.0 / 3.0, 1.0 / 3.0).post_translate((cell % 3) as f32 * 640.0, (cell / 3) as f32 * 380.0), None);
    };
    let weave = |windows: &[Window], seed: u32| {
        let mut w = Web::plan_between(area, windows, 1.25, &mut Rng::new(seed)).unwrap();
        while !w.woven() { w.arrived(); }
        w
    };
    for (i, seed) in [11, 52, 93, 204].into_iter().enumerate() { shoot(i as u32, &desk, &weave(&desk, seed)); }
    shoot(4, &[], &weave(&[], 9));
    let mut desk2 = desk.clone();
    let mut w = weave(&desk2, 11);
    for _ in 0..34 {
        desk2[0].frame.min += v(6.0, 3.0);
        desk2[0].frame.max += v(6.0, 3.0);
        w.follow(&desk2);
        w.tick(1.0 / 60.0);
    }
    println!("dragged 204 px: {} threads, torn {}", w.threads_left(), w.torn);
    shoot(5, &desk2, &w);
    sheet.save_png("/tmp/gaps.png").unwrap();
}

fn scrolling() {
    use spider_core::scenery::Window;
    type R = spider_core::mind::Rect;
    let mut sheet = Pixmap::new(1800, 1020).unwrap();
    let mut cell = 0;
    for (down, light, top) in [(6.0, true, 240.0), (-6.0, false, 240.0), (6.0, false, 0.0)] {
        let mut m = Mind::new(R { min: v(0.0, 0.0), max: v(1600.0, 900.0) }, 1.25, 4);
        let frame = R { min: v(300.0, top), max: v(1300.0, 860.0) };
        m.windows = vec![Window { id: 1, frame, filled: false, covered: false, buttons: V::default() }];
        let p = Painter::new([255, 138, 61], None);
        let senses = Senses { pointer: v(0.0, 0.0), human: false, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None };
        for _ in 0..300 { m.tick(0.016, senses); }
        m.stop();
        m.push(Act::Scroll { at: Some(v(800.0, 600.0)), down });
        while m.page.is_none() { m.tick(0.016, senses); }
        for i in 0..60 {
            if i % 10 == 5 {
                let mut out = Pixmap::new(1600, 900).unwrap();
                out.fill(Color::from_rgba8(26, 32, 58, 255));
                let c = if light { [240u8, 241, 245] } else { [38, 40, 48] };
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(c[0], c[1], c[2], 255));
                out.fill_rect(tiny_skia::Rect::from_ltrb(frame.min.x, frame.min.y, frame.max.x, frame.max.y).unwrap(), &paint, Transform::identity(), None);
                let n = Painter::canvas_px(1.25);
                let mut layer = Pixmap::new(n, n).unwrap();
                p.paint(&mut layer, &m, R { min: v(0.0, 0.0), max: v(1600.0, 900.0) });
                let o = Painter::origin(&m);
                out.draw_pixmap(o.x as i32, o.y as i32, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                let view = out.clone_rect(IntRect::from_xywh(650, (top as i32 - 100).max(0), 300, 340).unwrap()).unwrap();
                sheet.draw_pixmap((cell % 6) * 300, (cell / 6) * 340, view.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                cell += 1;
            }
            m.tick(0.016, senses);
        }
    }
    sheet.save_png("/tmp/scroll.png").unwrap();
}
