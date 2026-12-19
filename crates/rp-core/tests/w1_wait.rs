//! A slow check for a UAT case: on Linux, a PR to `w1-base` gets checks that take about 8 to 10 minutes.

#[cfg(target_os = "linux")]
#[test]
fn w1_wait() {
    std::thread::sleep(std::time::Duration::from_secs(480));
}
