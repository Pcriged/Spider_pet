//! Raises spiders on simulated people and keeps what they learned as the instincts every new
//! spider hatches with: `cargo run --release --example raise`, then build again.
//! `raise tap` leaves the instincts as they are and only adds what to make of pointing out misspelled
//! words, the newest thing it can do. `raise tell` does the same for telling how the PC is doing and has
//! to be followed by the other.
//! `raise cross` goes last and takes no time: how they like being told to stop is for each spider to find
//! out, so there are no lessons, only a little shyness about it.
//! `raise warn` comes after that and is the same for stopping them at a button.
//! `raise check` only reports how the present instincts do, on people it has never met.
use spider_core::brain::{instincts_file, Brain, Lesson, Net, Teacher, HEADS};
use spider_core::nursery::{spider, Days, Person, Temper};
use spider_core::vec2::Rng;
use spider_core::wits::{CROSS_INPUT, CROSS_SHY, INPUTS, TAP_INPUT, TELL_INPUT, WARN_INPUT, WARN_SHY};

const PUPILS: u32 = 96;
const HOURS: f32 = 4.0;

fn in_parallel<T: Send>(n: u32, job: impl Fn(u32) -> T + Sync) -> Vec<T> {
    // One core is left for whoever is using the PC.
    let hands = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1) as u32;
    let mut out: Vec<(u32, T)> = std::thread::scope(|s| {
        let job = &job;
        let threads: Vec<_> = (0..hands).map(|h| s.spawn(move || (h..n).step_by(hands as usize).map(|i| (i, job(i))).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

fn generation(nets: &[Net], round: u32) -> (Vec<Lesson>, Days) {
    let lives = in_parallel(PUPILS, |i| {
        let seed = 1000 * (round + 1) + i;
        let mut brain = Brain::with(nets.to_vec());
        // School is over at the end of the generation, not in the middle of it.
        brain.diligence = 0.0;
        brain.at_school = true;
        let mut m = spider(Some(brain), seed);
        // Some may try sooner than others.
        m.weave_after = Some([90.0, 120.0, 240.0, 480.0][seed as usize % 4]);
        let mut p = Person::new(Temper::ordinary(&mut Rng::new(seed * 7919)), seed);
        let mut days = Days::default();
        let mut lessons = vec![];
        for _ in 0..4 {
            days += p.live_with(&mut m, HOURS / 4.0);
            m.close_the_day();
            lessons.extend(m.wits.brain.as_mut().unwrap().take_lessons());
        }
        (lessons, days)
    });
    let mut days = Days::default();
    let mut lessons = vec![];
    for (l, d) in lives {
        lessons.extend(l);
        days += d;
    }
    (lessons, days)
}

/// Teaches `nets` the lessons, half of every batch being ones where something came of it. Not 0, `from`
/// is the first input it is to learn about.
fn school(nets: &[Net], all: &[Lesson], round: u32, from: usize, steps: usize) -> Vec<Net> {
    let telling: Vec<usize> = (0..all.len()).filter(|i| all[*i].y.abs() > 0.02).collect();
    let share = telling.len() as f32 / all.len() as f32;
    in_parallel(HEADS as u32, |h| {
        let mut rng = Rng::new(round * 100 + h + 1);
        let mut net = nets[h as usize].clone();
        let mut teacher = Teacher::default();
        teacher.from = from;
        for step in 0..steps {
            let picks: Vec<(usize, f32)> = (0..64)
                .map(|i| if i % 2 == 0 { (telling[(rng.unit() * telling.len() as f32) as usize % telling.len()], share / 0.5) } else { ((rng.unit() * all.len() as f32) as usize % all.len(), 1.0 / 0.5) })
                .collect();
            let rate = 0.003 * (1.0 - 0.9 * step as f32 / steps as f32);
            teacher.teach(&mut net, None, rate, picks.iter().map(|&(i, w)| (&all[i], w)).filter(|(l, _)| l.heads >> h & 1 == 1));
        }
        net
    })
}

fn report(name: &str, days: Days) {
    let [p, m, a] = days.per_hour();
    println!("{name:<34} petted {p:5.2}  moved {m:5.2}  sent away {a:5.3}  worth {:5.2} per hour, rolled up {:3.0}% of {} webs; of {} spun {} broken early, {} lasted; told {:?}, tapped {} and {} fixed", days.worth(), days.cleaned as f32 * 100.0 / days.webs.max(1) as f32, days.webs, days.fates[0], days.fates[1], days.fates[2], days.told, days.tapped, days.fixed);
}
/// Strangers: seeds no pupil has had.
fn meet(brain: impl Fn() -> Option<Brain> + Sync, temper: impl Fn(u32) -> Temper + Sync, warm_up: f32) -> Days {
    let mut all = Days::default();
    for d in in_parallel(40, |i| {
        let mut m = spider(brain(), 900_000 + i);
        let mut p = Person::new(temper(i), 900_000 + i);
        p.live_with(&mut m, warm_up);
        p.live_with(&mut m, 2.0)
    }) {
        all += d;
    }
    all
}

fn main() {
    let stranger = |i: u32| Temper::ordinary(&mut Rng::new(77_777 + i * 31));
    let random = || Brain::with((0..HEADS).map(|h| Net::random(&mut Rng::new(99 + h as u32))).collect());
    let task = std::env::args().nth(1);
    let shy = match task.as_deref() {
        Some("cross") => Some((CROSS_INPUT, CROSS_SHY)),
        Some("warn") => Some((WARN_INPUT, WARN_SHY)),
        _ => None,
    };
    if let Some((from, shy)) = shy {
        let mut nets = Brain::hatch().instincts();
        for net in &mut nets {
            net.forget_from(from);
            net.take_a_view(from, shy);
        }
        std::fs::write("src/instincts.bin", instincts_file(&nets)).unwrap();
        println!("wrote src/instincts.bin, {INPUTS} inputs");
        return;
    }
    let only_new = match task.as_deref() {
        Some("tell") => Some((TELL_INPUT, 20)),
        Some("tap") => Some((TAP_INPUT, 40)),
        _ => None,
    };
    if let Some((from, seed)) = only_new {
        let mut nets = Brain::hatch().instincts();
        // What it was already born with on this does not count, so that this can be done over.
        nets.iter_mut().for_each(|n| n.forget_from(from));
        let mut all: Vec<Lesson> = vec![];
        for round in 0..6 {
            let began = std::time::Instant::now();
            let (lessons, days) = generation(&nets, seed + round);
            all.extend(lessons.into_iter().filter(|l| l.x[from] != 0));
            report(&format!("generation {round}, {} lessons so far", all.len()), days);
            nets = school(&nets, &all, round, from, 2500);
            println!("   {:.0}s", began.elapsed().as_secs_f32());
        }
        std::fs::write("src/instincts.bin", instincts_file(&nets)).unwrap();
        println!("wrote src/instincts.bin, {INPUTS} inputs");
        return;
    }
    if task.as_deref() != Some("check") {
        let mut nets: Vec<Net> = (0..HEADS).map(|h| Net::random(&mut Rng::new(99 + h as u32))).collect();
        let mut all: Vec<Lesson> = vec![];
        for round in 0..3 {
            let began = std::time::Instant::now();
            let (lessons, days) = generation(&nets, round);
            report(&format!("generation {round}, {} lessons", lessons.len()), days);
            all.extend(lessons);
            nets = school(&nets, &all, round, 0, 5000);
            println!("   {:.0}s", began.elapsed().as_secs_f32());
        }
        std::fs::write("src/instincts.bin", instincts_file(&nets)).unwrap();
        println!("wrote src/instincts.bin");
        report("strangers, these instincts", meet(|| Some(Brain::with(nets.clone())), stranger, 0.0));
        return;
    }
    let odd = |_: u32| Temper::particular();
    // Any number of these can run side by side, picked by letter.
    let only = std::env::args().nth(2).unwrap_or_default();
    // How much it studies can be varied too, to see what that is worth.
    let diligence: f32 = std::env::args().nth(3).and_then(|d| d.parse().ok()).unwrap_or(1.0);
    let hatch = || {
        let mut b = Brain::hatch();
        b.diligence = diligence;
        b
    };
    let try_out = |letter: char, name: &str, run: &dyn Fn() -> Days| {
        if only.is_empty() || only.contains(letter) {
            report(name, run());
        }
    };
    try_out('a', "strangers, habits only", &|| meet(|| None, stranger, 0.0));
    try_out('b', "strangers, random brain", &|| meet(|| Some(random()), stranger, 0.0));
    try_out('c', "strangers, instincts", &|| meet(|| Some(hatch()), stranger, 0.0));
    try_out('d', "strangers, after 8 hours", &|| meet(|| Some(hatch()), stranger, 8.0));
    try_out('e', "odd person, habits only", &|| meet(|| None, odd, 0.0));
    try_out('f', "odd person, instincts", &|| meet(|| Some(hatch()), odd, 0.0));
    try_out('g', "odd person, after 5 hours", &|| meet(|| Some(hatch()), odd, 5.0));
    try_out('i', "aloof person, habits only", &|| meet(|| None, |_| Temper::aloof(), 0.0));
    try_out('j', "aloof person, instincts", &|| meet(|| Some(hatch()), |_| Temper::aloof(), 0.0));
    try_out('k', "aloof person, after 8 hours", &|| meet(|| Some(hatch()), |_| Temper::aloof(), 8.0));
    try_out('l', "tidy person, instincts", &|| meet(|| Some(hatch()), |_| Temper::tidy(), 0.0));
    try_out('m', "tidy person, after 8 hours", &|| meet(|| Some(hatch()), |_| Temper::tidy(), 8.0));
    try_out('n', "keeper of webs, instincts", &|| meet(|| Some(hatch()), |_| Temper::keeper(), 0.0));
    try_out('o', "keeper of webs, after 8 hours", &|| meet(|| Some(hatch()), |_| Temper::keeper(), 8.0));
    try_out('p', "tidy person, after 3 hours", &|| meet(|| Some(hatch()), |_| Temper::tidy(), 3.0));
    try_out('q', "fickle person, instincts", &|| meet(|| Some(hatch()), |_| Temper::fickle(), 0.0));
    try_out('r', "fickle person, after 3 hours", &|| meet(|| Some(hatch()), |_| Temper::fickle(), 3.0));
    try_out('h', "odd person, after 20 hours", &|| meet(|| Some(hatch()), odd, 20.0));
}
