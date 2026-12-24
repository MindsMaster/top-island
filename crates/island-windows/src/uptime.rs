use std::time::Duration;

use windows::Win32::System::WindowsProgramming::{
    QueryInterruptTimePrecise, QueryUnbiasedInterruptTimePrecise,
};

/// 开机至今 前者含睡眠 后者不含
pub fn uptime() -> (Duration, Duration) {
    let of = |ticks: u64| Duration::from_nanos(ticks * 100);
    unsafe {
        (
            of(QueryInterruptTimePrecise()),
            of(QueryUnbiasedInterruptTimePrecise()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_clocks_run_and_sleep_only_adds() {
        let (total, awake) = uptime();
        assert!(total + Duration::from_millis(1) >= awake);
        std::thread::sleep(Duration::from_millis(50));
        let (later, later_awake) = uptime();
        assert!(later - total >= Duration::from_millis(40));
        assert!(later_awake - awake >= Duration::from_millis(40));
    }
}
