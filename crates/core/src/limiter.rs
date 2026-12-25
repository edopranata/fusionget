use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

/// Pembatas kecepatan bersama: tiap potongan data memesan slot waktu berikutnya.
pub(crate) struct Limiter {
    state: Mutex<State>,
}

struct State {
    rate: u64,
    next: Instant,
}

impl Limiter {
    pub fn new(rate: u64) -> Self {
        Self {
            state: Mutex::new(State { rate, next: Instant::now() }),
        }
    }

    pub fn set_rate(&self, rate: u64) {
        let mut state = self.state.lock().unwrap();
        state.rate = rate;
        state.next = Instant::now();
    }

    pub async fn acquire(&self, bytes: usize) {
        let wait_until = {
            let mut state = self.state.lock().unwrap();
            if state.rate == 0 {
                return;
            }
            let slot = state.next.max(Instant::now());
            state.next = slot + Duration::from_secs_f64(bytes as f64 / state.rate as f64);
            slot
        };
        tokio::time::sleep_until(wait_until).await;
    }
}
