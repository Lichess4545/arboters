use std::time::Duration;

use tokio::time::Instant;

use super::Config;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pace {
    request_interval: Duration,
    rate_limit_backoff: Duration,
    next_request: Instant,
}

impl Pace {
    pub(super) fn new(config: &Config) -> Self {
        Self {
            request_interval: config.request_interval,
            rate_limit_backoff: config.rate_limit_backoff,
            next_request: Instant::now(),
        }
    }

    pub(super) fn allows_a_request(&self) -> bool {
        Instant::now() >= self.next_request
    }

    pub(super) fn space_out(&mut self) {
        self.wait(self.request_interval);
    }

    pub(super) fn back_off(&mut self) {
        self.wait(self.rate_limit_backoff);
    }

    fn wait(&mut self, gap: Duration) {
        self.next_request = Instant::now() + gap;
    }
}

#[cfg(test)]
mod tests;
