//! Webs made of real threads that hang, snap and fall. One kind fills a top corner of the screen;
//! the other surrounds a dialog, every strand leading to it, to call someone over.
use crate::mind::Rect;
use crate::scenery::{first_hit, top_at, Window};
use crate::lettering::{lay_out, HEIGHT, LINE};
use crate::vec2::{v, Rng, V};

const RADII: usize = 19;
const TURNS: usize = 13;
/// Threads are strung slightly short, so a cut makes the rest spring back.
const TENSION: f32 = 0.965;
const SNAP_STRETCH: f32 = 1.75;
const FALL_SECS: f32 = 1.5;
pub const GAUGE_RADIUS: f32 = 78.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Frame,
    Radius,
    Spiral,
    /// Barbs that turn a radius into an arrow.
    Arrow,
    /// Part of a letter.
    Ink,
}
pub struct Node {
    pub at: V,
    was: V,
    pinned: bool,
}
pub struct Thread {
    pub a: usize,
    pub b: usize,
    pub kind: Kind,
    rest: f32,
    strung: bool,
    /// Which letter it is part of.
    letter: Option<usize>,
    /// Seconds since this thread lost its last link to the screen edge.
    falling: Option<f32>,
}
impl Thread {
    pub fn opacity(&self) -> f32 {
        match (self.strung, self.falling) {
            (false, _) => 0.0,
            (true, None) => 1.0,
            (true, Some(t)) => (1.0 - t / FALL_SECS).max(0.0),
        }
    }
}

/// An end of a thread that is stuck to a window, at a fixed place on its frame.
struct Hold {
    node: usize,
    window: isize,
    /// Position on the frame, 0 to 1 each way.
    spot: V,
}

/// Keeps two points of a letter apart, so it holds its shape until something cuts it.
struct Brace {
    a: usize,
    b: usize,
    len: f32,
    letter: usize,
}

/// One stretch of the weaver's walk: go to `to`, then `lay` that thread behind it.
#[derive(Clone, Copy)]
struct Step {
    to: usize,
    lay: Option<usize>,
}

pub struct Web {
    pub nodes: Vec<Node>,
    pub threads: Vec<Thread>,
    pub hub: V,
    /// Where the weaver rests once finished.
    pub perch: V,
    /// Set when this web points at something: the box it surrounds.
    pub around: Option<(V, V)>,
    /// Screen area to draw into, with room below for falling strands.
    pub min: V,
    pub size: V,
    /// What a progress web says underneath.
    pub caption: Option<String>,
    /// What is written in it, if anything.
    pub message: Option<String>,
    /// Multiplies how fast it is woven.
    pub speed: f32,
    pub changed: bool,
    pub torn: bool,
    /// Seconds it has been up since it was finished.
    pub up: f32,
    /// What became of it has been taken note of.
    pub(crate) settled: bool,
    s: f32,
    /// How far from the hub a fly gets stuck; 0 if it does not catch flies.
    snare: f32,
    /// The middle of an orb, which the resting spider sits on.
    hub_node: Option<usize>,
    holds: Vec<Hold>,
    /// The part of the screen it may be drawn in, if its canvas moves with it.
    room: Option<Rect>,
    /// The windows it hangs from, as last seen.
    hosts: Vec<(isize, Rect)>,
    braces: Vec<Brace>,
    steps: Vec<Step>,
    /// Steps that make up the empty hoop of a progress web; the rest are earned.
    hoop: usize,
    /// How many steps may be taken for now.
    allowed: usize,
    next: usize,
    awake: f32,
    trail: Option<V>,
}

impl Web {
    /// Plans a web in the top right corner of `area`; nothing is strung yet.
    pub fn plan(min: V, max: V, s: f32, rng: &mut Rng) -> Web {
        let span = ((max.y - min.y) * 0.56).min((max.x - min.x) * 0.45);
        // Work in distances from the corner: x leftward, y downward.
        let to_screen = |p: V| v(max.x - p.x, min.y + p.y);
        let hub = v(span * 0.325, span * 0.325);
        let mut w = Web::blank(to_screen(hub), v(max.x - span * 1.06, min.y), v(span * 1.06, span * 1.35), s);
        let mut add = |p: V, pinned: bool| {
            let at = to_screen(p);
            w.nodes.push(Node { at, was: at, pinned });
            w.nodes.len() - 1
        };
        let hub_node = add(hub, false);

        // Each radius runs from the hub to a screen edge or to the bridge between the two edges.
        let mut ends = vec![];
        for i in 0..RADII {
            let a = (i as f32 + rng.range(-0.2, 0.2)) / RADII as f32 * std::f32::consts::TAU;
            let d = V::from_angle(a);
            let reach = |gap: f32, speed: f32| if speed > 1e-4 { gap / speed } else { f32::MAX };
            let edge = reach(hub.x, -d.x).min(reach(hub.y, -d.y));
            let bridge = reach(span - hub.x - hub.y, d.x + d.y);
            let on_bridge = bridge < edge;
            let mut end = hub + d * edge.min(bridge);
            if on_bridge {
                // The pull of the radii bows the bridge inward.
                let along = (end.x / span - 0.5) * 2.0;
                end = end.lerp(hub, 0.16 * (1.0 - along * along).max(0.0));
            }
            ends.push((d, end, on_bridge));
        }
        let end_nodes: Vec<usize> = ends.iter().map(|&(_, e, on_bridge)| add(e, !on_bridge)).collect();
        let left = add(v(span, 0.0), true);
        let low = add(v(0.0, span), true);

        let ring_limit = span * 0.35;
        let mut rungs = vec![[0usize; TURNS]; RADII];
        for (i, &(d, end, _)) in ends.iter().enumerate() {
            let full = (end.dist(hub) * 0.9).min(ring_limit);
            for (k, rung) in rungs[i].iter_mut().enumerate() {
                let f = 0.13 + 0.87 * (k as f32 + i as f32 / RADII as f32) / TURNS as f32;
                *rung = add(hub + d * (full * f * rng.range(0.985, 1.015)), false);
            }
        }

        let mut bridge: Vec<usize> = (0..RADII).filter(|&i| ends[i].2).collect();
        bridge.sort_by(|&a, &b| ends[b].1.x.total_cmp(&ends[a].1.x));
        let path: Vec<usize> = [left].into_iter().chain(bridge.iter().map(|&i| end_nodes[i])).chain([low]).collect();
        w.steps.push(Step { to: left, lay: None });
        for p in path.windows(2) {
            w.lay(p[0], p[1], Kind::Frame);
        }
        // Radii alternate sides, the way a real weaver balances the load.
        let order = (0..RADII).map(|i| (i * 8) % RADII);
        for i in order {
            w.steps.push(Step { to: hub_node, lay: None });
            let mut from = hub_node;
            for &r in &rungs[i] {
                w.lay(from, r, Kind::Radius);
                from = r;
            }
            w.lay(from, end_nodes[i], Kind::Radius);
        }
        let spiral: Vec<usize> = (0..TURNS).flat_map(|k| (0..RADII).map(move |i| (i, k))).map(|(i, k)| rungs[i][k]).rev().collect();
        w.steps.push(Step { to: spiral[0], lay: None });
        for p in spiral.windows(2) {
            w.lay(p[0], p[1], Kind::Spiral);
        }
        w.steps.push(Step { to: hub_node, lay: None });
        w.hub_node = Some(hub_node);
        w.snare = span * 0.32;
        w
    }

    /// Plans a web in some gap between windows and screen edges, hung from whatever is around it.
    /// None when there is no gap to speak of.
    pub fn plan_between(area: Rect, windows: &[Window], s: f32, rng: &mut Rng) -> Option<Web> {
        const LOOKS: usize = 40;
        const RINGS: usize = 11;
        let tau = std::f32::consts::TAU;
        let (near, far) = (62.0 * s, 330.0 * s);
        type Hit = (f32, V, Option<Window>);

        // Try spots at random and keep the one with the most to hold on to, windows above all.
        let mut best: Option<(f32, V, Vec<Hit>)> = None;
        for _ in 0..260 {
            let hub = v(rng.range(area.min.x + near, area.max.x - near), rng.range(area.min.y + near, area.max.y - near));
            if top_at(windows, hub, near * 0.8).is_some_and(|w| w.solid()) {
                continue;
            }
            let turn = rng.unit() / LOOKS as f32 * tau;
            let mut hits: Vec<Hit> = vec![];
            for i in 0..LOOKS {
                let a = turn + i as f32 / LOOKS as f32 * tau;
                let dir = V::from_angle(a);
                let (d, host) = first_hit(area, windows, hub, dir);
                if d < far {
                    hits.push((a, hub + dir * d, host));
                }
            }
            if hits.len() < 8 {
                continue;
            }
            // The hub has to sit inside its anchors, so no gap between them may reach half a turn.
            let gap = |i: usize| (hits[(i + 1) % hits.len()].0 - hits[i].0).rem_euclid(tau);
            let widest = (0..hits.len()).max_by(|&i, &j| gap(i).total_cmp(&gap(j)))?;
            if gap(widest) > 2.75 {
                continue;
            }
            let mut hosts: Vec<isize> = hits.iter().filter_map(|h| h.2.map(|w| w.id)).collect();
            hosts.sort();
            hosts.dedup();
            let held = hits.iter().filter(|h| h.2.is_some()).count() as f32 / LOOKS as f32;
            let score = hosts.len() as f32 * 0.5 + held + hits.len() as f32 / LOOKS as f32 * 0.6 + rng.unit() * 0.9;
            if best.as_ref().is_none_or(|b| score > b.0) {
                let first = (widest + 1) % hits.len();
                hits.rotate_left(first);
                best = Some((score, hub, hits));
            }
        }
        let (_, hub, hits) = best?;

        // A handful of anchors, always including both sides of the widest gap.
        let mut anchors: Vec<Hit> = vec![hits[0]];
        let between = |a: f32, b: f32| (b - a).rem_euclid(tau);
        for h in &hits[1..] {
            if between(anchors.last().unwrap().0, h.0) > 0.62 {
                anchors.push(*h);
            }
        }
        let last = *hits.last().unwrap();
        if anchors.last().unwrap().0 != last.0 {
            if anchors.len() > 3 && between(anchors.last().unwrap().0, last.0) < 0.35 {
                anchors.pop();
            }
            anchors.push(last);
        }
        if anchors.len() < 3 {
            return None;
        }

        let mut w = Web::blank(hub, hub, v(0.0, 0.0), s);
        w.room = Some(area);
        let hub_node = w.node(hub, false);
        let pins: Vec<usize> = anchors
            .iter()
            .map(|(_, at, host)| {
                let n = w.node(*at, true);
                if let Some(win) = host {
                    let size = win.frame.max - win.frame.min;
                    let spot = v((at.x - win.frame.min.x) / size.x.max(1.0), (at.y - win.frame.min.y) / size.y.max(1.0));
                    w.holds.push(Hold { node: n, window: win.id, spot });
                    if !w.hosts.iter().any(|h| h.0 == win.id) {
                        w.hosts.push((win.id, win.frame));
                    }
                }
                n
            })
            .collect();

        // Radii end on the frame that joins the anchors.
        let sides = anchors.len();
        let mut on_side: Vec<Vec<(f32, usize)>> = vec![vec![]; sides];
        let mut ends = vec![];
        for i in 0..RADII {
            let a = (i as f32 + rng.range(-0.18, 0.18)) / RADII as f32 * tau;
            let dir = V::from_angle(a);
            let j = (0..sides).find(|&j| between(anchors[j].0, a) <= between(anchors[j].0, anchors[(j + 1) % sides].0))?;
            let (p, q) = (anchors[j].1, anchors[(j + 1) % sides].1);
            let side = q - p;
            let along = cross(p - hub, dir) / cross(dir, side);
            let end = if along < 0.06 {
                pins[j]
            } else if along > 0.94 {
                pins[(j + 1) % sides]
            } else {
                // The pull of the radii bows the frame inward.
                let k = (along - 0.5) * 2.0;
                let at = (p + side * along).lerp(hub, 0.13 * (1.0 - k * k));
                let n = w.node(at, false);
                on_side[j].push((along, n));
                n
            };
            ends.push(end);
        }
        ends.dedup();
        if ends.len() > 1 && ends[0] == *ends.last().unwrap() {
            ends.pop();
        }
        let mut reach: Vec<f32> = ends.iter().map(|&e| w.nodes[e].at.dist(hub)).collect();
        reach.sort_by(f32::total_cmp);
        let limit = reach[reach.len() / 2] * 1.25;
        w.snare = limit * 0.85;

        let spokes = ends.len();
        let rungs: Vec<Vec<usize>> = (0..spokes)
            .map(|i| {
                let arm = w.nodes[ends[i]].at - hub;
                let full = (arm.len() * 0.88).min(limit);
                let dir = arm.norm_or(v(0.0, -1.0));
                (0..RINGS)
                    .map(|k| {
                        let f = 0.14 + 0.86 * (k as f32 + i as f32 / spokes as f32) / RINGS as f32;
                        let wobble = rng.range(0.985, 1.015);
                        w.node(hub + dir * (full * f * wobble), false)
                    })
                    .collect()
            })
            .collect();

        w.steps.push(Step { to: pins[0], lay: None });
        for j in 0..sides {
            on_side[j].sort_by(|p, q| p.0.total_cmp(&q.0));
            let mut from = pins[j];
            for to in on_side[j].iter().map(|p| p.1).chain([pins[(j + 1) % sides]]) {
                w.lay(from, to, Kind::Frame);
                from = to;
            }
        }
        for (i, rung) in rungs.iter().enumerate() {
            // Out along one, back in along the next.
            let mut chain: Vec<usize> = [hub_node].into_iter().chain(rung.iter().copied()).chain([ends[i]]).collect();
            if i % 2 == 0 {
                chain.reverse();
            }
            w.steps.push(Step { to: chain[0], lay: None });
            for p in chain.windows(2) {
                w.lay(p[0], p[1], Kind::Radius);
            }
        }
        let spiral: Vec<usize> = (0..RINGS).flat_map(|k| (0..spokes).map(move |i| (i, k))).map(|(i, k)| rungs[i][k]).rev().collect();
        w.steps.push(Step { to: spiral[0], lay: None });
        for p in spiral.windows(2) {
            w.lay(p[0], p[1], Kind::Spiral);
        }
        w.steps.push(Step { to: hub_node, lay: None });
        w.hub_node = Some(hub_node);
        w.fit_canvas();
        Some(w)
    }

    /// Keeps the canvas around the threads, however far a window has carried them.
    fn fit_canvas(&mut self) {
        let Some(room) = self.room else { return };
        let laying = !self.woven();
        let (mut lo, mut hi) = (self.hub, self.hub);
        for n in self.threads.iter().filter(|t| laying || t.strung).flat_map(|t| [t.a, t.b]) {
            let p = self.nodes[n].at;
            (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p.x), lo.y.min(p.y), hi.x.max(p.x), hi.y.max(p.y));
        }
        let edge = 24.0 * self.s;
        let need = Rect { min: v((lo.x - edge).max(room.min.x), (lo.y - edge).max(room.min.y)), max: v((hi.x + edge).min(room.max.x), (hi.y + edge).min(room.max.y)) };
        let has = self.min + self.size;
        if need.min.x >= self.min.x && need.min.y >= self.min.y && need.max.x <= has.x && need.max.y <= has.y {
            return;
        }
        // With room to spare, so that it seldom changes.
        let spare = 170.0 * self.s;
        let lo = v((need.min.x - spare).clamp(room.min.x, room.max.x - 64.0).floor(), (need.min.y - spare).clamp(room.min.y, room.max.y - 64.0).floor());
        let hi = v((need.max.x + spare).min(room.max.x).max(lo.x + 64.0), (need.max.y + spare).min(room.max.y).max(lo.y + 64.0));
        (self.min, self.size) = (lo, hi - lo);
    }

    /// Keeps hold of the windows it hangs from. True when any of them moved or went away.
    pub fn follow(&mut self, windows: &[Window]) -> bool {
        let mut stirred = false;
        let mut lost = vec![];
        for (id, was) in &mut self.hosts {
            match windows.iter().find(|w| w.id == *id && w.solid()) {
                None => lost.push(*id),
                Some(w) => {
                    if w.frame.min.dist(was.min) + w.frame.max.dist(was.max) < 1.0 {
                        continue;
                    }
                    *was = w.frame;
                    stirred = true;
                    let size = w.frame.max - w.frame.min;
                    for h in self.holds.iter().filter(|h| h.window == *id) {
                        let n = &mut self.nodes[h.node];
                        n.at = w.frame.min + v(h.spot.x * size.x, h.spot.y * size.y);
                        n.was = n.at;
                    }
                }
            }
        }
        if stirred {
            self.awake = self.awake.max(4.0);
        }
        if !lost.is_empty() {
            for h in self.holds.iter().filter(|h| lost.contains(&h.window)) {
                self.nodes[h.node].pinned = false;
            }
            self.holds.retain(|h| !lost.contains(&h.window));
            self.hosts.retain(|h| !lost.contains(&h.0));
            self.torn = true;
            self.drop_unattached();
        }
        stirred || !lost.is_empty()
    }

    /// Plans a web across the whole of `min..max` that closes in on the box `lo..hi`.
    /// None when the box leaves no room around it.
    pub fn plan_around(lo: V, hi: V, min: V, max: V, s: f32) -> Option<Web> {
        let mut web = Web::surround(lo, hi, min, max, s, true)?;
        web.around = Some((lo, hi));
        web.finish_at_perch();
        Some(web)
    }

    /// Plans a web with words woven into the middle of it, in the upper part of `min..max`.
    pub fn plan_message(text: &str, min: V, max: V, s: f32) -> Option<Web> {
        let room = v((max.x - min.x) * 0.66, (max.y - min.y) * 0.42);
        // The largest lettering that fits.
        let (unit, layout) = (0..)
            .map(|i| (15.0 - i as f32 * 0.5) * s)
            .take_while(|u| *u > 3.0 * s)
            .map(|u| (u, lay_out(text, room.x / u)))
            .find(|(u, l)| l.size.y * u <= room.y)?;
        let size = layout.size * unit;
        if layout.lines.is_empty() {
            return None;
        }
        let corner = v((min.x + max.x - size.x) * 0.5, min.y + (max.y - min.y) * 0.4 - size.y * 0.5);
        let pad = v(26.0, 14.0) * s;
        let (lo, hi) = (corner - pad, corner + size + pad);
        let mut web = Web::surround(lo, hi, min, max, s, false)?;
        web.message = Some(text.to_string());

        // Every line hangs between two threads strung across the gap, which its letters are tied to.
        let margin = 14.0 * s;
        let (left, right) = (lo.x - margin, hi.x + margin);
        let mut letters = 0;
        let mut all_rails: Vec<Vec<(f32, usize)>> = vec![];
        let mut runs: Vec<(usize, Vec<usize>)> = vec![];
        let mut ties = vec![];
        for (row, line) in layout.lines.iter().enumerate() {
            let place = |p: V| corner + p * unit;
            let (top, bottom) = (row as f32 * LINE, row as f32 * LINE + HEIGHT);
            // Points on these two threads, by x, shared between the thread and the letters.
            let mut rails: [Vec<(f32, usize)>; 2] = [vec![], vec![]];
            for letter in line {
                let mut mine: Vec<usize> = vec![];
                for stroke in &letter.strokes {
                    let mut run: Vec<usize> = vec![];
                    let mut held = false;
                    for (i, &p) in stroke.iter().enumerate() {
                        // Long strokes get joints in between, so they bend when they break loose.
                        if i > 0 {
                            let from = stroke[i - 1];
                            let joints = (from.dist(p) / 1.6).ceil() as usize;
                            for k in 1..joints {
                                run.push(web.node(place(from.lerp(p, k as f32 / joints as f32)), false));
                            }
                        }
                        let at = place(p);
                        let rail = if (p.y - top).abs() < 0.01 { Some(0) } else if (p.y - bottom).abs() < 0.01 { Some(1) } else { None };
                        let known = mine.iter().chain(&run).copied().find(|&n| web.nodes[n].at.dist(at) < 0.5);
                        held |= rail.is_some() || known.is_some_and(|n| mine.contains(&n));
                        let node = known.unwrap_or_else(|| web.node(at, false));
                        if let (Some(r), None) = (rail, known) {
                            rails[r].push((at.x, node));
                        }
                        run.push(node);
                    }
                    if !held {
                        // Tie it to the nearest part of the same letter, or failing that to the thread above.
                        let near = run
                            .iter()
                            .flat_map(|&a| mine.iter().map(move |&b| (a, b)))
                            .map(|(a, b)| (web.nodes[a].at.dist(web.nodes[b].at), a, b))
                            .min_by(|x, y| x.0.total_cmp(&y.0));
                        match near.filter(|n| n.0 < unit * 2.2) {
                            Some((_, a, b)) => ties.push((b, a)),
                            None => {
                                let a = *run.iter().min_by(|a, b| web.nodes[**a].at.y.total_cmp(&web.nodes[**b].at.y)).unwrap();
                                let up = v(web.nodes[a].at.x, place(v(0.0, top)).y);
                                let hook = web.node(up, false);
                                rails[0].push((up.x, hook));
                                ties.push((hook, a));
                            }
                        }
                    }
                    mine.extend(&run);
                    runs.push((letters, run));
                }
                web.brace(&mut mine, letters);
                letters += 1;
            }
            for (r, y) in [top, bottom].into_iter().enumerate() {
                let y = place(v(0.0, y)).y;
                let (a, b) = (web.frame_joint(v(left, y)), web.frame_joint(v(right, y)));
                rails[r].sort_by(|p, q| p.0.total_cmp(&q.0));
                let mut chain: Vec<usize> = [a].into_iter().chain(rails[r].iter().map(|p| p.1)).chain([b]).collect();
                if r == 1 {
                    chain.reverse();
                }
                web.steps.push(Step { to: chain[0], lay: None });
                for p in chain.windows(2) {
                    web.lay(p[0], p[1], Kind::Radius);
                }
            }
            all_rails.extend(rails);
        }
        // Short threads between the rows, and up and down to the frame, keep the lines from
        // sagging into each other.
        let apart = 74.0 * s;
        let spots = ((right - left) / apart).round().max(1.0) as usize;
        let nearest = |rail: &[(f32, usize)], x: f32| rail.iter().copied().filter(|p| (p.0 - x).abs() < apart * 0.5).min_by(|p, q| (p.0 - x).abs().total_cmp(&(q.0 - x).abs())).map(|p| p.1);
        let rows = all_rails.len();
        for k in 0..spots {
            let x = left + (k as f32 + 0.5) / spots as f32 * (right - left);
            for (rail, frame_y) in [(0, lo.y - margin), (rows - 1, hi.y + margin)] {
                if let Some(n) = nearest(&all_rails[rail], x) {
                    let joint = web.frame_joint(v(web.nodes[n].at.x, frame_y));
                    ties.push((joint, n));
                }
            }
            for gap in (1..rows - 1).step_by(2) {
                if let (Some(a), Some(b)) = (nearest(&all_rails[gap], x), nearest(&all_rails[gap + 1], x)) {
                    ties.push((a, b));
                }
            }
        }
        for (a, b) in ties {
            web.steps.push(Step { to: a, lay: None });
            web.lay(a, b, Kind::Radius);
        }
        for (letter, run) in runs {
            web.steps.push(Step { to: run[0], lay: None });
            for p in run.windows(2) {
                web.lay(p[0], p[1], Kind::Ink);
                web.threads.last_mut().unwrap().letter = Some(letter);
            }
        }
        web.finish_at_perch();
        Some(web)
    }
    /// Stiffens a letter by holding each of its points to three of its corners.
    fn brace(&mut self, points: &mut Vec<usize>, letter: usize) {
        points.sort();
        points.dedup();
        let extreme = |f: fn(V) -> f32| points.iter().copied().max_by(|&a, &b| f(self.nodes[a].at).total_cmp(&f(self.nodes[b].at)));
        let corners = [extreme(|p| -p.x - p.y), extreme(|p| p.x + p.y), extreme(|p| p.x - p.y)];
        for &p in points.iter() {
            for c in corners.iter().flatten().filter(|&&c| c != p) {
                let len = self.nodes[p].at.dist(self.nodes[*c].at) * TENSION;
                self.braces.push(Brace { a: p, b: *c, len, letter });
            }
        }
    }
    /// A letter that has lost a stroke goes limp.
    fn unbrace(&mut self, broken: &[usize]) {
        if !broken.is_empty() {
            self.braces.retain(|b| !broken.contains(&b.letter));
        }
    }

    /// A node at `at` spliced into the frame thread that passes there.
    fn frame_joint(&mut self, at: V) -> usize {
        let near = |t: &Thread, nodes: &[Node]| distance_to_segment(at, nodes[t.a].at, nodes[t.b].at);
        let i = (0..self.threads.len())
            .filter(|&i| self.threads[i].kind == Kind::Frame)
            .min_by(|&p, &q| near(&self.threads[p], &self.nodes).total_cmp(&near(&self.threads[q], &self.nodes)))
            .expect("a message web has a frame");
        let (a, b) = (self.nodes[self.threads[i].a].at, self.nodes[self.threads[i].b].at);
        let d = b - a;
        let along = (((at - a).x * d.x + (at - a).y * d.y) / (d.x * d.x + d.y * d.y).max(1e-3)).clamp(0.02, 0.98);
        let joint = self.node(a + d * along, false);
        // The old thread now ends at the joint, and a new one carries on from there.
        let end = std::mem::replace(&mut self.threads[i].b, joint);
        self.threads[i].rest *= along;
        let rest = (b - a).len() * (1.0 - along) * TENSION;
        self.threads.push(Thread { a: joint, b: end, kind: Kind::Frame, rest, strung: false, falling: None, letter: None });
        let step = self.steps.iter().position(|s| s.lay == Some(i)).expect("every thread is laid in some step");
        self.steps[step].to = joint;
        self.steps.insert(step + 1, Step { to: end, lay: Some(self.threads.len() - 1) });
        joint
    }
    fn finish_at_perch(&mut self) {
        let perch = self.node(self.perch, true);
        self.steps.push(Step { to: perch, lay: None });
    }
    /// Whether the thread being laid now is part of a letter.
    pub fn writing(&self) -> bool {
        self.steps.get(self.next).and_then(|s| s.lay).is_some_and(|t| self.threads[t].kind == Kind::Ink)
    }

    /// The web around a gap `lo..hi`. When `calling`, every strand runs to the screen edge and carries arrows.
    fn surround(lo: V, hi: V, min: V, max: V, s: f32, calling: bool) -> Option<Web> {
        const STRANDS: usize = 30;
        const RINGS: usize = 5;
        let margin = 14.0 * s;
        let (a, b) = (v(lo.x - margin, lo.y - margin), v(hi.x + margin, hi.y + margin));
        let (w, h) = (b.x - a.x, b.y - a.y);
        let center = (a + b) * 0.5;
        let mut web = Web::blank(center, min, max - min, s);
        web.perch = perch_beside(lo, hi, min, max, s);
        // Even spacing along the box's outline, each strand fanning straight out to the screen edge.
        let outline = |t: f32| {
            let d = t * 2.0 * (w + h);
            if d < w {
                v(a.x + d, a.y)
            } else if d < w + h {
                v(b.x, a.y + d - w)
            } else if d < 2.0 * w + h {
                v(b.x - (d - w - h), b.y)
            } else {
                v(a.x, b.y - (d - 2.0 * w - h))
            }
        };
        let strands: Vec<Option<(V, V, f32)>> = (0..STRANDS)
            .map(|i| {
                let start = outline((i as f32 + 0.5) / STRANDS as f32);
                let dir = (start - center).norm_or(v(0.0, -1.0));
                let edge = |p: f32, d: f32, lo: f32, hi: f32| if d > 1e-4 { (hi - p) / d } else if d < -1e-4 { (lo - p) / d } else { f32::MAX };
                let len = edge(start.x, dir.x, min.x, max.x).min(edge(start.y, dir.y, min.y, max.y));
                (len > 40.0 * s).then_some((start, dir, len))
            })
            .collect();
        if strands.iter().flatten().count() < STRANDS / 4 {
            return None;
        }

        let pitch = 25.0 * s;
        let mut rungs = vec![[usize::MAX; RINGS]; STRANDS];
        let mut chains = vec![vec![]; STRANDS];
        let mut tips = vec![];
        for (i, strand) in strands.iter().enumerate() {
            let Some((start, dir, len)) = *strand else { continue };
            // A dialog holds the strands that point at it. A message hangs from the screen edges alone.
            chains[i].push(web.node(start, calling));
            for (k, rung) in rungs[i].iter_mut().enumerate() {
                let d = (pitch * (k + 1) as f32).min(len * 0.8 * (k + 1) as f32 / RINGS as f32);
                *rung = web.node(start + dir * d, false);
                chains[i].push(*rung);
            }
            if i % 3 == 1 && calling {
                let mut d = pitch * RINGS as f32 + 45.0 * s;
                while d < len - 60.0 * s {
                    let tip = web.node(start + dir * d, false);
                    chains[i].push(tip);
                    tips.push((tip, dir));
                    d += 105.0 * s;
                }
            }
            // A message only needs a few strands to hang from.
            if calling || i % 3 == 0 {
                chains[i].push(web.node(start + dir * len, true));
            }
        }

        if !calling {
            // Nothing in the middle to lean on, so the gap gets a frame of its own.
            let inner: Vec<usize> = chains.iter().filter_map(|c| c.first().copied()).collect();
            web.steps.push(Step { to: inner[0], lay: None });
            for i in 0..inner.len() {
                web.lay(inner[i], inner[(i + 1) % inner.len()], Kind::Frame);
            }
        }
        // Out along one strand, back in along the next.
        let mut outward = true;
        for chain in chains.iter().filter(|c| !c.is_empty()) {
            let walk: Vec<usize> = if outward { chain.clone() } else { chain.iter().rev().copied().collect() };
            web.steps.push(Step { to: walk[0], lay: None });
            for p in walk.windows(2) {
                web.lay(p[0], p[1], Kind::Radius);
                if let Some(&(tip, dir)) = tips.iter().find(|t| t.0 == p[1]) {
                    for side in [-1.0, 1.0] {
                        let barb = web.node(web.nodes[tip].at + (dir * 24.0 + dir.perp() * (15.0 * side)) * s, false);
                        web.lay(tip, barb, Kind::Arrow);
                        web.steps.push(Step { to: tip, lay: None });
                    }
                }
            }
            outward = !outward;
        }
        for k in (0..RINGS).rev() {
            let mut fresh = true;
            for i in 0..STRANDS {
                let j = (i + 1) % STRANDS;
                if rungs[i][k] == usize::MAX || rungs[j][k] == usize::MAX {
                    fresh = true;
                    continue;
                }
                if std::mem::take(&mut fresh) {
                    web.steps.push(Step { to: rungs[i][k], lay: None });
                }
                web.lay(rungs[i][k], rungs[j][k], Kind::Spiral);
            }
        }
        Some(web)
    }
    /// A small web on a hoop that fills from the middle outward as a job advances.
    pub fn plan_gauge(center: V, s: f32) -> Web {
        const SPOKES: usize = 14;
        const RINGS: usize = 9;
        let r = GAUGE_RADIUS * s;
        let half = v(r + 26.0 * s, r + 26.0 * s);
        let mut web = Web::blank(center, center - half, v(half.x * 2.0, half.y * 2.0 + 60.0 * s), s);
        web.caption = Some(String::new());
        web.perch = center + v(-r - 46.0 * s, 0.0);
        let turn = |i: usize, extra: f32| V::from_angle((i as f32 + extra) / SPOKES as f32 * std::f32::consts::TAU);
        let hub = web.node(center, false);
        let rim: Vec<usize> = (0..SPOKES).map(|i| web.node(center + turn(i, 0.0) * r, true)).collect();
        let mut rungs = vec![[0usize; RINGS]; SPOKES];
        for (i, spoke) in rungs.iter_mut().enumerate() {
            for (k, rung) in spoke.iter_mut().enumerate() {
                let f = 0.12 + 0.8 * (k as f32 + i as f32 / SPOKES as f32) / RINGS as f32;
                *rung = web.node(center + turn(i, 0.0) * (r * f), false);
            }
        }
        web.steps.push(Step { to: rim[0], lay: None });
        for i in 0..SPOKES {
            web.lay(rim[i], rim[(i + 1) % SPOKES], Kind::Frame);
        }
        for i in 0..SPOKES {
            let mut chain = vec![hub];
            chain.extend(rungs[i]);
            chain.push(rim[i]);
            // In along one spoke, out along the next.
            if i % 2 == 0 {
                chain.reverse();
            }
            web.steps.push(Step { to: chain[0], lay: None });
            for p in chain.windows(2) {
                web.lay(p[0], p[1], Kind::Radius);
            }
        }
        let spiral: Vec<usize> = (0..RINGS).flat_map(|k| (0..SPOKES).map(move |i| (i, k))).map(|(i, k)| rungs[i][k]).collect();
        web.steps.push(Step { to: spiral[0], lay: None });
        web.hoop = web.steps.len();
        web.allowed = web.hoop;
        for p in spiral.windows(2) {
            web.lay(p[0], p[1], Kind::Spiral);
        }
        web
    }
    /// Allows the gauge to be filled up to `share`, 0 to 1.
    pub fn fill_to(&mut self, share: f32) {
        self.allowed = self.hoop + ((self.steps.len() - self.hoop) as f32 * share.clamp(0.0, 1.0)).round() as usize;
    }
    /// Spun for no purpose but its own: no words, no gauge, no call for attention.
    pub fn of_its_own(&self) -> bool {
        self.message.is_none() && !self.is_gauge() && self.around.is_none()
    }
    pub fn begun(&self) -> bool {
        self.next > 0
    }
    /// How many windows it hangs from.
    pub fn hosts(&self) -> usize {
        self.hosts.len()
    }
    /// From the middle to about where the outermost turn is.
    pub fn radius(&self) -> f32 {
        self.snare
    }
    pub fn is_gauge(&self) -> bool {
        self.caption.is_some()
    }
    /// Whether something flying past `p` would stick.
    pub fn catches(&self, p: V) -> bool {
        self.intact() && p.dist(self.hub) < self.snare && p.dist(self.hub) > self.snare * 0.33
    }

    fn blank(hub: V, min: V, size: V, s: f32) -> Web {
        Web { nodes: vec![], threads: vec![], hub, perch: hub, around: None, min, size, caption: None, message: None, speed: 1.0, changed: true, torn: false, up: 0.0, settled: false, s, snare: 0.0, hub_node: None, holds: vec![], room: None, hosts: vec![], braces: vec![], steps: vec![], hoop: 0, allowed: usize::MAX, next: 0, awake: 0.0, trail: None }
    }
    fn node(&mut self, at: V, pinned: bool) -> usize {
        self.nodes.push(Node { at, was: at, pinned });
        self.nodes.len() - 1
    }

    fn lay(&mut self, a: usize, b: usize, kind: Kind) {
        let rest = self.nodes[a].at.dist(self.nodes[b].at) * TENSION;
        self.threads.push(Thread { a, b, kind, rest, strung: false, falling: None, letter: None });
        self.steps.push(Step { to: b, lay: Some(self.threads.len() - 1) });
    }

    pub fn woven(&self) -> bool {
        self.next >= self.steps.len()
    }
    pub fn intact(&self) -> bool {
        self.woven() && !self.torn
    }
    pub fn gone(&self) -> bool {
        self.torn && self.threads.iter().all(|t| !t.strung)
    }
    pub fn moving(&self) -> bool {
        self.awake > 0.0
    }
    pub fn threads_left(&self) -> usize {
        self.threads.iter().filter(|t| t.strung && t.falling.is_none()).count()
    }

    /// Where the weaver should walk next.
    pub fn next_stop(&self) -> Option<V> {
        self.steps.get(self.next).filter(|_| self.next < self.allowed).map(|s| self.nodes[s.to].at)
    }
    pub fn arrived(&mut self) {
        if let Some(t) = self.steps.get(self.next).and_then(|s| s.lay) {
            self.threads[t].strung = true;
        }
        self.next += 1;
        self.changed = true;
    }
    /// The end of the last laid thread, while the weaver is still paying out the next one.
    pub fn paying_out_from(&self) -> Option<V> {
        let t = self.steps.get(self.next)?.lay?;
        Some(self.nodes[self.threads[t].a].at)
    }

    /// The threads that are up, or before it is begun, those that will be.
    fn standing(&self) -> impl Iterator<Item = &Thread> {
        self.threads.iter().filter(|t| !self.begun() || t.strung && t.falling.is_none())
    }
    /// How far the nearest of its threads is from `p`.
    pub fn reach(&self, p: V) -> f32 {
        self.standing().map(|t| distance_to_segment(p, self.nodes[t.a].at, self.nodes[t.b].at)).fold(f32::MAX, f32::min)
    }
    /// How much of it lies across `r`, 0 to 1.
    pub fn across(&self, r: &Rect) -> f32 {
        self.standing().filter(|t| r.contains(self.nodes[t.a].at)).count() as f32 / self.standing().count().max(1) as f32
    }
    /// Moves the pointer to `to`, cutting whatever it crosses on the way.
    pub fn swipe(&mut self, to: V, dt: f32) -> usize {
        let Some(from) = self.trail.replace(to) else { return 0 };
        let sweep = to - from;
        if sweep.len() < 1.0 {
            return 0;
        }
        let nodes = &self.nodes;
        let mut cut = 0;
        let mut broken = vec![];
        for t in &mut self.threads {
            if t.strung && t.falling.is_none() && crosses(from, to, nodes[t.a].at, nodes[t.b].at) {
                t.strung = false;
                broken.extend(t.letter);
                cut += 1;
            }
        }
        if cut == 0 {
            return 0;
        }
        self.unbrace(&broken);
        // Loose ends are flicked along with the hand that broke them.
        let flick = sweep * (0.35 * (dt * 60.0).recip().min(1.0)).min(3.2 * self.s / sweep.len());
        for n in self.nodes.iter_mut().filter(|n| !n.pinned) {
            let near = 1.0 - distance_to_segment(n.at, from, to) / (60.0 * self.s);
            if near > 0.0 {
                n.was = n.was - flick * near;
            }
        }
        self.torn = true;
        self.drop_unattached();
        cut
    }
    pub fn forget_pointer(&mut self) {
        self.trail = None;
    }

    /// Hauls everything in toward `hands`, a little further each time. `done` goes from 0 to 1.
    pub fn reel_in(&mut self, hands: V, done: f32, dt: f32) {
        self.torn = true;
        self.awake = 0.0;
        self.changed = true;
        let pull = 1.0 - (-(1.2 + 7.0 * done * done) * dt).exp();
        for n in &mut self.nodes {
            n.pinned = false;
            let arm = n.at - hands;
            // Wound around as it comes, the near parts fastest.
            let turn = 2.6 * dt * (260.0 * self.s / (arm.len() + 120.0 * self.s));
            n.at = hands + arm.rot(turn) * (1.0 - pull);
            n.was = n.at;
        }
        for t in self.threads.iter_mut().filter(|t| t.falling.is_some()) {
            t.falling = None;
        }
    }

    /// Lets go of the screen, so the whole web falls away.
    pub fn release(&mut self) {
        if self.threads.iter().all(|t| !t.strung || t.falling.is_some()) {
            self.torn = true;
            return;
        }
        for n in &mut self.nodes {
            n.pinned = false;
        }
        self.torn = true;
        self.drop_unattached();
    }

    /// Starts the fall of every thread that no longer leads to a pinned node.
    fn drop_unattached(&mut self) {
        let mut held: Vec<bool> = self.nodes.iter().map(|n| n.pinned).collect();
        loop {
            let mut spread = false;
            for t in self.threads.iter().filter(|t| t.strung && t.falling.is_none()) {
                if held[t.a] != held[t.b] {
                    (held[t.a], held[t.b]) = (true, true);
                    spread = true;
                }
            }
            if !spread {
                break;
            }
        }
        for t in self.threads.iter_mut().filter(|t| t.strung && t.falling.is_none() && !held[t.a]) {
            t.falling = Some(0.0);
        }
        self.awake = 5.0;
    }

    pub fn tick(&mut self, dt: f32) {
        if self.intact() {
            self.up += dt;
        }
        if self.awake <= 0.0 {
            return;
        }
        self.changed = true;
        self.awake -= dt;
        const STEP: f32 = 1.0 / 120.0;
        for _ in 0..((dt / STEP).round() as usize).clamp(1, 8) {
            self.physics(STEP);
        }
        let mut snapped = false;
        let mut broken = vec![];
        for t in &mut self.threads {
            if let Some(age) = &mut t.falling {
                *age += dt;
                self.awake = self.awake.max(0.1);
                if *age >= FALL_SECS {
                    t.strung = false;
                    t.falling = None;
                }
            } else if t.strung && self.nodes[t.a].at.dist(self.nodes[t.b].at) > t.rest * SNAP_STRETCH + 2.0 * self.s {
                t.strung = false;
                broken.extend(t.letter);
                snapped = true;
            }
        }
        if let Some(h) = self.hub_node {
            self.hub = self.nodes[h].at;
            self.perch = self.hub;
        }
        if snapped {
            self.torn = true;
            self.unbrace(&broken);
            self.drop_unattached();
        }
        self.fit_canvas();
    }

    fn physics(&mut self, dt: f32) {
        let pull = v(0.0, 900.0 * self.s * dt * dt);
        let mut loose = vec![true; self.nodes.len()];
        for t in self.threads.iter().filter(|t| t.strung) {
            (loose[t.a], loose[t.b]) = (false, false);
        }
        for (n, loose) in self.nodes.iter_mut().zip(loose) {
            if n.pinned || loose {
                n.was = n.at;
                continue;
            }
            let drift = (n.at - n.was) * 0.98;
            n.was = n.at;
            n.at = n.at + drift + pull;
        }
        let rounds = if self.message.is_some() { 40 } else { 14 };
        for _ in 0..rounds {
            for b in &self.braces {
                let d = self.nodes[b.b].at - self.nodes[b.a].at;
                let len = d.len().max(1e-3);
                let fix = d * ((len - b.len) / len * 0.5);
                self.nodes[b.a].at += fix;
                self.nodes[b.b].at += -fix;
            }
            for t in self.threads.iter().filter(|t| t.strung) {
                let (a, b) = (self.nodes[t.a].at, self.nodes[t.b].at);
                let d = b - a;
                let len = d.len().max(1e-3);
                // Thread only pulls; it cannot push.
                if len <= t.rest {
                    continue;
                }
                let fix = d * ((len - t.rest) / len);
                match (self.nodes[t.a].pinned, self.nodes[t.b].pinned) {
                    (false, false) => {
                        self.nodes[t.a].at += fix * 0.5;
                        self.nodes[t.b].at += -fix * 0.5;
                    }
                    (false, true) => self.nodes[t.a].at += fix,
                    (true, false) => self.nodes[t.b].at += -fix,
                    (true, true) => {}
                }
            }
        }
    }
}

/// A spot next to the box `lo..hi` with room for the spider: below if possible, else above or beside.
pub fn perch_beside(lo: V, hi: V, min: V, max: V, s: f32) -> V {
    let (room, mid) = (66.0 * s, (lo + hi) * 0.5);
    let x = mid.x.clamp(min.x + room, max.x - room);
    if hi.y + room * 1.7 < max.y {
        v(x, hi.y + room)
    } else if lo.y - room * 1.7 > min.y {
        v(x, lo.y - room)
    } else if hi.x + room * 1.7 < max.x {
        v(hi.x + room, mid.y)
    } else if lo.x - room * 1.7 > min.x {
        v(lo.x - room, mid.y)
    } else {
        v(x, hi.y - room)
    }
}

fn cross(a: V, b: V) -> f32 {
    a.x * b.y - a.y * b.x
}
fn crosses(p: V, q: V, a: V, b: V) -> bool {
    let (d1, d2) = (cross(q - p, a - p), cross(q - p, b - p));
    let (d3, d4) = (cross(b - a, p - a), cross(b - a, q - a));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}
fn distance_to_segment(p: V, a: V, b: V) -> f32 {
    let d = b - a;
    let t = (((p - a).x * d.x + (p - a).y * d.y) / (d.x * d.x + d.y * d.y).max(1e-3)).clamp(0.0, 1.0);
    p.dist(a + d * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn woven() -> Web {
        let mut w = Web::plan(v(0.0, 0.0), v(1920.0, 1140.0), 1.25, &mut Rng::new(4));
        while !w.woven() {
            w.arrived();
        }
        w
    }

    #[test]
    fn every_thread_gets_strung_inside_its_canvas() {
        let w = woven();
        assert_eq!(w.threads_left(), w.threads.len());
        for n in &w.nodes {
            assert!(n.at.x >= w.min.x && n.at.x <= w.min.x + w.size.x + 0.5 && n.at.y >= w.min.y && n.at.y <= w.min.y + w.size.y, "{:?}", n.at);
        }
    }
    #[test]
    fn a_resting_pointer_or_a_near_miss_breaks_nothing() {
        let mut w = woven();
        assert_eq!(w.swipe(w.hub + v(20.0, 7.0), 0.016), 0);
        assert_eq!(w.swipe(w.hub + v(20.0, 7.0), 0.016), 0);
        w.forget_pointer();
        w.swipe(v(100.0, 900.0), 0.016);
        assert_eq!(w.swipe(v(900.0, 1000.0), 0.016), 0);
        assert!(w.intact());
    }
    #[test]
    fn one_swipe_tears_a_hole_and_the_rest_still_hangs() {
        let mut w = woven();
        let whole = w.threads_left();
        w.swipe(w.hub + v(-90.0, 60.0), 0.016);
        assert!(w.swipe(w.hub + v(90.0, 60.0), 0.016) > 3);
        for _ in 0..600 {
            w.tick(0.016);
        }
        let left = w.threads_left();
        assert!(left < whole && left > whole / 2, "{left} of {whole} left");
        assert!(!w.moving() && !w.intact() && !w.gone());
    }
    #[test]
    fn a_pointing_web_leads_to_the_dialog_and_leaves_it_clear() {
        let (lo, hi) = (v(700.0, 400.0), v(1150.0, 650.0));
        let mut w = Web::plan_around(lo, hi, v(0.0, 0.0), v(1920.0, 1140.0), 1.25).unwrap();
        while !w.woven() {
            w.arrived();
        }
        assert!(w.threads.iter().all(|t| t.strung));
        for t in &w.threads {
            for k in 0..=10 {
                let p = w.nodes[t.a].at.lerp(w.nodes[t.b].at, k as f32 / 10.0);
                assert!(p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y, "thread crosses the dialog at {p:?}");
            }
            if t.kind == Kind::Arrow {
                assert!(w.nodes[t.a].at.dist(w.hub) < w.nodes[t.b].at.dist(w.hub), "arrow points away");
            }
        }
        assert!(Web::plan_around(v(0.0, 0.0), v(1920.0, 1140.0), v(0.0, 0.0), v(1920.0, 1140.0), 1.25).is_none());
        // A dialog against an edge still gets strands on its open sides.
        assert!(Web::plan_around(v(1500.0, 800.0), v(1920.0, 1140.0), v(0.0, 0.0), v(1920.0, 1140.0), 1.25).is_some());
    }
    #[test]
    fn a_message_is_woven_whole_and_every_letter_holds() {
        for text in ["SOME PIG", "a-b: \"it's\" = 100%? #1!", "Merry Christmas from the spider, it really goes on for quite a while", "."] {
            let mut w = Web::plan_message(text, v(0.0, 0.0), v(1920.0, 1140.0), 1.25).unwrap();
            while !w.woven() {
                w.arrived();
            }
            let edges = |p: V| p.x < 1.0 || p.y < 1.0 || p.x > 1919.0 || p.y > 1139.0;
            assert!(w.nodes.iter().all(|n| !n.pinned || edges(n.at) || n.at == w.perch), "{text}: held in mid-air");
            let before: Vec<V> = w.nodes.iter().map(|n| n.at).collect();
            // Checks what hangs on what, without cutting anything.
            w.drop_unattached();
            let loose = w.threads.iter().filter(|t| t.falling.is_some()).count();
            assert_eq!(loose, 0, "{text}");
            for n in &w.nodes {
                assert!(n.at.x >= -0.5 && n.at.x <= 1920.5 && n.at.y >= -0.5 && n.at.y <= 1140.5);
            }
            for _ in 0..240 {
                w.tick(0.016);
            }
            assert!(w.threads_left() + 6 > w.threads.len(), "{text}: holds its own weight");
// Lone marks may swing, but the lettering as a whole stays where it can be read.
            let mut sag: Vec<f32> = w.threads.iter().filter(|t| t.kind == Kind::Ink).map(|t| w.nodes[t.a].at.dist(before[t.a])).collect();
            sag.sort_by(f32::total_cmp);
            assert!(sag[sag.len() * 9 / 10] < 60.0, "{text}: sags {}", sag[sag.len() * 9 / 10]);
        }
        assert!(Web::plan_message("日本", v(0.0, 0.0), v(1920.0, 1140.0), 1.25).is_none());
    }
    fn scene(windows: &[(f32, f32, f32, f32)]) -> (Rect, Vec<Window>) {
        let area = Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };
        let list = windows.iter().enumerate().map(|(i, &(x, y, w, h))| Window { id: i as isize + 1, frame: Rect { min: v(x, y), max: v(x + w, y + h) }, filled: false, covered: false, buttons: V::default() }).collect();
        (area, list)
    }
    fn wove(area: Rect, windows: &[Window], seed: u32) -> Option<Web> {
        let mut w = Web::plan_between(area, windows, 1.25, &mut Rng::new(seed))?;
        while !w.woven() {
            w.arrived();
        }
        Some(w)
    }

    #[test]
    fn gap_webs_hang_from_real_edges_and_hold() {
        for (area, windows) in [scene(&[]), scene(&[(400.0, 200.0, 500.0, 600.0), (1250.0, 350.0, 500.0, 500.0)]), scene(&[(500.0, 300.0, 900.0, 560.0)])] {
            let mut hung = 0;
            for seed in 1..22 {
                let mut w = wove(area, &windows, seed * 131).expect("there is room");
                assert!(w.threads.iter().all(|t| t.strung));
                for n in w.nodes.iter().filter(|n| n.pinned) {
                    let on = |r: &Rect| {
                        let inside = n.at.x > r.min.x - 1.0 && n.at.x < r.max.x + 1.0 && n.at.y > r.min.y - 1.0 && n.at.y < r.max.y + 1.0;
                        let edge = [n.at.x - r.min.x, r.max.x - n.at.x, n.at.y - r.min.y, r.max.y - n.at.y].iter().any(|d| d.abs() < 1.0);
                        inside && edge
                    };
                    assert!(on(&area) || windows.iter().any(|w| on(&w.frame)), "anchored in mid-air at {:?}", n.at);
                }
                hung += !w.hosts.is_empty() as u32;
                let whole = w.threads_left();
                w.awake = 4.0;
                for _ in 0..240 {
                    w.tick(0.016);
                }
                assert_eq!(w.threads_left(), whole, "falls apart by itself, seed {seed}");
            }
            assert!(windows.is_empty() || hung > 14, "only {hung} used a window");
        }
        // Nowhere to go when a window covers nearly everything.
        let (area, full) = scene(&[(10.0, 10.0, 1900.0, 1120.0)]);
        assert!(wove(area, &full, 5).is_none());
    }
    #[test]
    fn a_web_stretches_with_its_window_then_rips() {
        let (area, windows) = scene(&[(300.0, 200.0, 500.0, 600.0), (1100.0, 250.0, 500.0, 600.0)]);
        let mut seen = 0;
        for seed in 1..40 {
            let mut w = wove(area, &windows, seed * 77).unwrap();
            if w.hosts.is_empty() {
                continue;
            }
            seen += 1;
            let id = w.hosts[0].0;
            let mut moved = windows.clone();
            let slide = |list: &mut Vec<Window>, by: V| list.iter_mut().filter(|w| w.id == id).for_each(|w| { w.frame.min += by; w.frame.max += by; });
            slide(&mut moved, v(4.0, 3.0));
            assert!(w.follow(&moved));
            for _ in 0..60 {
                w.tick(0.016);
            }
            assert!(w.intact(), "a nudge is nothing, seed {seed}");
            for _ in 0..80 {
                slide(&mut moved, v(0.0, 12.0));
                w.follow(&moved);
                w.tick(0.016);
            }
            assert!(w.torn, "seed {seed}");
        }
        assert!(seen > 25);
    }
    #[test]
    fn closing_a_window_lets_go_of_its_threads() {
        let (area, windows) = scene(&[(500.0, 300.0, 900.0, 560.0)]);
        let mut w = (1..50).filter_map(|seed| wove(area, &windows, seed)).find(|w| !w.hosts.is_empty()).unwrap();
        let whole = w.threads_left();
        assert!(!w.follow(&windows));
        assert!(w.follow(&[]) && w.torn);
        for _ in 0..200 {
            w.tick(0.016);
        }
        assert!(w.threads_left() <= whole && w.holds.is_empty());
    }
    #[test]
    fn a_message_comes_down_when_its_anchors_are_cut() {
        let mut w = Web::plan_message("SOME PIG", v(0.0, 0.0), v(1920.0, 1140.0), 1.25).unwrap();
        while !w.woven() {
            w.arrived();
        }
        // All the way round, close to the screen edge.
        for p in [v(6.0, 6.0), v(1914.0, 6.0), v(1914.0, 1134.0), v(6.0, 1134.0), v(6.0, 6.0)] {
            w.swipe(p, 0.016);
        }
        for _ in 0..200 {
            w.tick(0.016);
        }
        assert!(w.gone(), "{} threads still up", w.threads_left());
    }
    #[test]
    fn a_released_web_falls_away_completely() {
        let mut w = woven();
        w.release();
        for _ in 0..200 {
            w.tick(0.016);
        }
        assert!(w.gone());
    }
}
