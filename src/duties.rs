//! Useful work: showing how far a job has come, and how the agent it stands for is getting on.
use crate::mind::{Act, Fx, Mind, Mood, Senses};
use crate::vec2::{v, V};
use crate::web::{Web, GAUGE_RADIUS};

pub struct Job {
    pub label: String,
    /// 0 to 1, or None when nobody can say.
    pub value: Option<f32>,
    /// Some(true) once finished, Some(false) once failed.
    pub outcome: Option<bool>,
    age: f32,
    /// Seconds without news before the job is taken for lost.
    patience: f32,
    since_news: f32,
    celebrated: f32,
}
impl Job {
    fn share(&self) -> f32 {
        match (self.outcome, self.value) {
            (Some(true), _) => 1.0,
            (_, Some(v)) => v,
            // Always moving, never quite there.
            _ => 0.92 * (1.0 - (-self.age / 70.0).exp()),
        }
    }
    fn caption(&self) -> String {
        match (self.outcome, self.value) {
            (Some(true), _) => format!("{} · done", self.label),
            (_, Some(v)) => format!("{} · {:.0}%", self.label, v * 100.0),
            _ => self.label.clone(),
        }
    }
}

impl Mind {
    pub fn home(&self) -> V {
        self.roost.unwrap_or(self.den_spot())
    }
    /// Its place in the bottom right corner, where progress webs hang wherever it lives.
    fn den_spot(&self) -> V {
        crate::mind::home_of(self.work_area, self.body.s) - v(self.den * 135.0 * self.body.s, 0.0)
    }
    pub(crate) fn gauge_center(&self) -> V {
        let s = self.body.s;
        let home = self.den_spot();
        v((home.x - self.den * 90.0 * s).min(self.work_area.max.x - (GAUGE_RADIUS + 34.0) * s), home.y - 175.0 * s)
    }
    pub(crate) fn set_gauge(&mut self) {
        if let (Some(web), Some(job)) = (self.web.as_mut().filter(|w| w.is_gauge()), &self.job) {
            web.fill_to(job.share());
            let caption = job.caption();
            if web.caption.as_ref() != Some(&caption) {
                web.caption = Some(caption);
                web.changed = true;
            }
        }
    }

    pub fn progress(&mut self, label: Option<String>, value: Option<f32>, outcome: Option<bool>, patience: f32) {
        self.quiet = 0.0;
        match &mut self.job {
            Some(job) if job.outcome.is_none() => {
                job.label = label.unwrap_or(std::mem::take(&mut job.label));
                job.value = value.or(job.value);
                job.outcome = outcome;
                job.patience = patience;
                job.since_news = 0.0;
                // Bad news does not wait for the weaving to finish.
                if outcome == Some(false) && self.whim {
                    self.abandon();
                }
            }
            _ => {
                if self.whim || matches!(self.now, Some(Act::Weave)) {
                    self.abandon();
                }
                if self.alert.is_none() {
                    self.drop_web();
                }
                let label = label.unwrap_or("Working".into());
                self.job = Some(Job { label, value, outcome, age: 0.0, patience, since_news: 0.0, celebrated: 0.0 });
            }
        }
    }
    pub fn end_job(&mut self) {
        if self.job.take().is_some() && self.alert.is_none() {
            self.drop_web();
        }
    }

    pub(crate) fn tend_job(&mut self, dt: f32, senses: Senses) {
        let s = self.body.s;
        self.quiet = 0.0;
        self.mood = Mood::Idle;
        let Some(job) = &mut self.job else { return };
        job.age += dt;
        job.since_news += dt;
        if job.outcome.is_none() && job.since_news > job.patience {
            return self.end_job();
        }
        if job.outcome == Some(false) {
            let text = format!("{} failed", job.label);
            self.end_job();
            self.bubble = Some((text, 9.0));
            return self.start_whim(Act::PlayDead { secs: 5.5 });
        }
        let gauge = self.web.as_ref().is_some_and(|w| w.is_gauge() && !w.torn);
        if self.web.is_some() && !gauge {
            return; // The old web is still falling.
        }
        self.set_gauge();
        let full = self.web.as_ref().is_some_and(Web::woven);
        if !full && !senses.fullscreen && self.web.as_ref().is_none_or(|w| w.next_stop().is_some()) {
            return self.start_whim(Act::Weave);
        }
        let Some(job) = &mut self.job else { return };
        if job.outcome == Some(true) {
            let first = job.celebrated == 0.0;
            job.celebrated += dt;
            let (over, label) = (job.celebrated > 7.0, job.label.clone());
            if first {
                self.bubble = Some((format!("{label} finished!"), 6.0));
                let at = self.body.pos;
                for i in 0..22u8 {
                    let fling = V::from_angle(self.rng.range(-2.7, -0.4)) * (self.rng.range(70.0, 150.0) * s);
                    self.emit(Fx::Confetti { at, fling, hue: i }, 1.7);
                }
                return self.start_whim(Act::Hop);
            }
            if over {
                self.end_job();
            }
            return;
        }
        if let Some(perch) = self.web.as_ref().map(|w| w.perch) {
            if self.body.pos.dist(perch) > 10.0 * s {
                return self.start_whim(Act::Perch { at: perch });
            }
        }
        self.body.vel = V::default();
    }

    /// The agent this spider stands for has started on something.
    pub fn agent_works(&mut self, text: String) {
        let news = self.agent.is_none() || self.alert.is_some() || !text.is_empty();
        self.stop_pointing();
        self.agent_age = 0.0;
        self.quiet = 0.0;
        // Hooks repeat this after every step; that is no reason to break stride.
        if !news {
            return;
        }
        if self.whim {
            self.abandon();
        }
        if !text.is_empty() {
            self.bubble = Some((text.clone(), 3.0));
        }
        self.agent = Some(text);
    }
    pub fn agent_finished(&mut self, text: String) {
        self.stop_pointing();
        self.agent = None;
        self.push(Act::Hop);
        self.push(Act::Say { text: if text.is_empty() { "Done!".into() } else { text }, secs: 6.0 });
    }

    pub(crate) fn pace_about(&mut self, dt: f32) {
        let s = self.body.s;
        self.quiet = 0.0;
        self.mood = Mood::Idle;
        self.agent_age += dt;
        // No agent thinks for this long: its session must have died.
        if self.agent_age > 2700.0 {
            self.agent = None;
            return;
        }
        self.next_drip -= dt;
        if self.next_drip <= 0.0 {
            self.next_drip = 1.5;
            let at = self.body.pos + v(0.0, -30.0) * s;
            self.emit(Fx::Thought { at }, 1.4);
        }
        let side = if (self.body.clock / 3.4) as u32 % 2 == 0 { -48.0 } else { 30.0 };
        let goal = self.home() + v(side * s, 0.0);
        self.body.run_to(goal, 62.0 * s, dt);
    }
}

#[cfg(test)]
mod tests {
    use crate::mind::{Mind, Rect, Senses};
    use crate::vec2::v;

    fn senses(ledge: Option<Rect>) -> Senses {
        Senses { pointer: v(40.0, 900.0), human: true, untouched: 1.0, away: 1.0, fullscreen: false, ledge }
    }
    fn run(m: &mut Mind, secs: f32, ledge: Option<Rect>) -> Vec<&'static str> {
        let mut seen = vec![];
        for _ in 0..(secs * 60.0) as usize {
            m.tick(1.0 / 60.0, senses(ledge));
            if seen.last() != Some(&m.doing()) {
                seen.push(m.doing());
            }
        }
        seen
    }
    fn resident() -> Mind {
        let mut m = Mind::new(Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) }, 1.25, 11);
        run(&mut m, 6.0, None);
        m
    }

    #[test]
    fn a_job_fills_its_web_then_celebrates_and_clears_up() {
        let mut m = resident();
        m.progress(Some("Build".into()), Some(0.0), None, 60.0);
        run(&mut m, 14.0, None);
        let empty = m.web.as_ref().unwrap().threads_left();
        m.progress(None, Some(0.5), None, 60.0);
        run(&mut m, 8.0, None);
        let half = m.web.as_ref().unwrap().threads_left();
        m.progress(None, None, Some(true), 60.0);
        run(&mut m, 8.0, None);
        let web = m.web.as_ref().unwrap();
        assert!(web.woven() && empty < half && half < web.threads.len(), "{empty} {half} {}", web.threads.len());
        run(&mut m, 14.0, None);
        assert!(m.web.is_none() && m.job.is_none());
    }
    #[test]
    fn a_failed_job_kills_the_spider_briefly() {
        let mut m = resident();
        m.progress(Some("Build".into()), None, None, 60.0);
        run(&mut m, 4.0, None);
        m.progress(None, None, Some(false), 60.0);
        assert!(run(&mut m, 0.5, None).contains(&"play_dead"));
        run(&mut m, 8.0, None);
        assert!(m.doing() != "play_dead" && m.job.is_none());
    }
    fn board(id: isize, x: f32, y: f32) -> crate::scenery::Window {
        crate::scenery::Window { id, frame: Rect { min: v(x, y), max: v(x + 700.0, y + 400.0) }, filled: false, covered: false, buttons: v(0.0, 0.0) }
    }
    #[test]
    fn hangs_on_when_its_window_moves_and_falls_when_it_closes() {
        let mut m = resident();
        m.windows = vec![board(1, 400.0, 200.0), board(2, 300.0, 700.0)];
        m.push(crate::mind::Act::Perch { at: v(600.0, 300.0) });
        run(&mut m, 3.0, None);
        assert_eq!(m.stands_on(), Some(1));
        let start = m.body.pos;
        for _ in 0..60 {
            m.windows[0].frame.min += v(5.0, 1.0);
            m.windows[0].frame.max += v(5.0, 1.0);
            run(&mut m, 0.017, None);
        }
        assert_eq!(m.doing(), "cling");
        assert!(m.body.pos.dist(start + v(300.0, 60.0)) < 12.0, "{:?} from {start:?}", m.body.pos);
        run(&mut m, 1.0, None);
        assert!(m.lean.len() < 0.5);
        // The other window is right below.
        m.windows.remove(0);
        let seen = run(&mut m, 2.5, None);
        assert!(seen.contains(&"fall"), "{seen:?}");
        assert!((m.body.pos.y - 700.0).abs() < 3.0, "lands on the next window: {:?}", m.body.pos);
        assert_eq!(m.stands_on(), Some(2));
        // Covered or maximised is not closed.
        m.windows[0].filled = true;
        assert!(!run(&mut m, 1.0, None).contains(&"fall"));
    }
    #[test]
    fn scrolls_from_the_top_of_the_window() {
        use crate::mind::Act;
        let mut m = resident();
        m.windows = vec![board(1, 400.0, 200.0), board(2, 60.0, 90.0)];
        let scroll = |x: f32, y: f32, down: f32| Act::Scroll { at: Some(v(x, y)), down };
        for (down, sign) in [(5.0, -1.0), (-5.0, 1.0)] {
            m.push(scroll(700.0, 450.0, down));
            let (mut hauled, mut before) = (0.0, None);
            for _ in 0..400 {
                run(&mut m, 0.017, None);
                if let (Some(a), Some(b)) = (before, m.page.map(|p| p.offset)) {
                    hauled += b - a;
                }
                before = m.page.map(|p| p.offset);
                if before.is_some() && m.doing() == "scroll" {
                    assert!((m.body.pos.y - 200.0).abs() < 22.0 && (m.body.pos.x - 700.0).abs() < 8.0, "{:?}", m.body.pos);
                }
            }
            assert!(hauled * sign > 100.0, "page went {hauled}");
            assert!(m.page.is_none() && m.doing() != "scroll");
        }
        // One long scroll, but not across two windows.
        m.push(scroll(700.0, 450.0, 2.0));
        m.push(scroll(710.0, 460.0, 2.0));
        assert_eq!(m.queued(), 1);
        m.push(scroll(100.0, 120.0, 2.0));
        assert_eq!(m.queued(), 2);
        run(&mut m, 6.0, None);
        assert_eq!(m.stands_on(), Some(2));
        // With no window there it still works on the spot.
        m.windows.clear();
        m.push(scroll(900.0, 600.0, 3.0));
        run(&mut m, 1.5, None);
        assert!(m.page.is_none() && m.body.pos.dist(v(900.0, 600.0)) < 80.0, "{} {:?}", m.page.is_some(), m.body.pos);
    }
    #[test]
    fn helps_a_person_scroll_for_as_long_as_they_do() {
        let mut m = resident();
        m.windows = vec![board(1, 1000.0, 300.0), board(2, 100.0, 300.0)];
        let scroll = |m: &mut Mind, x: f32, down: f32, secs: f32| {
            for _ in 0..(secs * 10.0) as usize {
                m.help_scroll(v(x, 500.0), down);
                run(m, 0.1, None);
            }
        };
        m.help_scroll(v(1300.0, 500.0), 0.1);
        run(&mut m, 0.2, None);
        assert_ne!(m.doing(), "scroll", "a crumb is not a scroll");
        scroll(&mut m, 1300.0, 0.4, 4.0);
        assert_eq!((m.doing(), m.stands_on()), ("scroll", Some(1)));
        let down = m.page.unwrap().offset;
        scroll(&mut m, 1300.0, -0.4, 1.0);
        assert!(m.page.unwrap().offset > down + 20.0, "turns round at once");
        scroll(&mut m, 400.0, 1.0, 1.5);
        assert_eq!((m.doing(), m.stands_on()), ("scroll", Some(2)), "goes to the other window");
        run(&mut m, 0.8, None);
        assert!(m.page.is_none() && m.doing() == "scroll", "waits with the page in hand");
        run(&mut m, 1.2, None);
        assert_ne!(m.doing(), "scroll");
        // One click of the wheel is enough to come running, and it does not get stuck there.
        m.help_scroll(v(1300.0, 500.0), 1.0);
        assert!(run(&mut m, 4.0, None).contains(&"scroll"));
        assert_ne!(m.doing(), "scroll");
        // Work comes first.
        m.progress(Some("Build".into()), Some(0.2), None, 60.0);
        run(&mut m, 1.0, None);
        scroll(&mut m, 1300.0, 1.0, 1.0);
        assert_ne!(m.doing(), "scroll");
    }
    #[test]
    fn cleans_up_any_web_by_throwing_it_off_the_screen() {
        for message in [None, Some("SOME PIG")] {
            let mut m = resident();
            match message {
                Some(text) => assert!(m.write(text.into(), None, 8.0)),
                None => m.push(crate::mind::Act::Weave),
            }
            // The corner web is caught half finished, the words whole.
            run(&mut m, 14.0, None);
            assert!(m.web.is_some());
            assert!(m.tidy());
            let seen = run(&mut m, 3.0, None);
            assert!(seen.contains(&"clean") && m.ball.is_some(), "{seen:?}");
            run(&mut m, 9.0, None);
            assert!(m.web.is_none() && m.ball.is_none() && m.doing() != "clean", "{}", m.doing());
        }
    }
    #[test]
    fn writes_faster_when_asked() {
        let time = |speed: f32| {
            let mut m = resident();
            m.write("SOME PIG".into(), None, speed);
            let mut secs = 0.0;
            while !m.web.as_ref().is_some_and(|w| w.woven()) {
                run(&mut m, 0.1, None);
                secs += 0.1;
                assert!(secs < 90.0);
            }
            secs
        };
        let (slow, normal, fast) = (time(0.5), time(1.0), time(3.0));
        println!("slow {slow} normal {normal} fast {fast}");
        assert!(slow > normal * 1.6 && fast < normal * 0.6);
    }
    #[test]
    fn a_silent_job_is_given_up() {
        let mut m = resident();
        m.progress(Some("Build".into()), None, None, 12.0);
        run(&mut m, 30.0, None);
        assert!(m.job.is_none() && m.web.is_none());
    }
    #[test]
    fn rides_a_window_and_falls_when_it_closes() {
        let mut m = resident();
        let mut window = Rect { min: v(500.0, 300.0), max: v(1200.0, 700.0) };
        m.push(crate::mind::Act::Ride);
        run(&mut m, 4.0, Some(window));
        assert!((m.body.pos.y - 300.0).abs() < 2.0, "{:?}", m.body.pos);
        window.min.y += 80.0;
        window.max.y += 80.0;
        run(&mut m, 0.1, Some(window));
        assert!((m.body.pos.y - 380.0).abs() < 4.0, "moves with the window: {:?}", m.body.pos);
        let seen = run(&mut m, 3.0, None);
        assert!(seen.contains(&"fall"), "{seen:?}");
        assert!(m.body.pos.y > 1000.0);
        m.push(crate::mind::Act::Ride);
        run(&mut m, 45.0, Some(window));
        assert!(!m.riding(), "a ride comes to an end");
    }
    #[test]
    fn flies_get_eaten_or_leave() {
        for seed in 1..12 {
            let mut m = Mind::new(Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) }, 1.25, seed * 77);
            run(&mut m, 6.0, None);
            m.release_fly();
            run(&mut m, 110.0, None);
            assert!(m.fly.is_none(), "seed {seed}");
        }
    }
    #[test]
    fn delivers_a_message_and_goes_home() {
        let mut m = resident();
        m.push(crate::mind::Act::Remind { text: "Stretch".into(), secs: 6.0 });
        run(&mut m, 5.0, None);
        assert_eq!(m.bubble.as_ref().map(|b| b.0.as_str()), Some("Stretch"));
        assert!(m.body.pos.y < 300.0);
        run(&mut m, 14.0, None);
        assert!(m.body.pos.y > 900.0 && m.silk.is_none(), "{:?} {}", m.body.pos, m.doing());
    }
}
