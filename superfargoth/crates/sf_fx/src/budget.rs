//! What gives way when more runs than the budget allows.

/// The most that runs at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub instances: usize,
    pub particles: u32,
}

/// What one running emitter weighs, and how much it is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    /// How big it is, and how far from the eye.
    pub size_m: f32,
    pub distance_m: f32,
    pub age_s: f32,
    pub particles: u32,
}

impl Load {
    /// About the angle it takes up in view.
    fn seen(&self) -> f32 {
        self.size_m / self.distance_m.max(0.1)
    }
}

impl Budget {
    /// Which of `running` must go: the least seen first, of equals the oldest.
    #[must_use]
    pub fn over(&self, running: &[Load]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..running.len()).collect();
        order.sort_by(|a, b| {
            let (a, b) = (&running[*a], &running[*b]);
            a.seen().total_cmp(&b.seen()).then(b.age_s.total_cmp(&a.age_s))
        });
        let (mut instances, mut particles) = (running.len(), running.iter().map(|l| u64::from(l.particles)).sum::<u64>());
        order
            .into_iter()
            .take_while(|i| {
                let over = instances > self.instances || particles > u64::from(self.particles);
                if over {
                    instances -= 1;
                    particles -= u64::from(running[*i].particles);
                }
                over
            })
            .collect()
    }
}
