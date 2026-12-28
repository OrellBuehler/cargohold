use std::{fs, time::Instant};

use opentelemetry::{KeyValue, metrics::Meter};

const TICKS: f64 = 100.0;

fn memory() -> Option<i64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kilobytes: i64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

fn processor_time() -> Option<[f64; 2]> {
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace().skip(11);
    let mut next = || Some(fields.next()?.parse::<f64>().ok()? / TICKS);
    Some([next()?, next()?])
}

pub(crate) fn observe(meter: &Meter) {
    let started = Instant::now();
    meter
        .f64_observable_gauge("process.uptime")
        .with_description("The time the process has been running.")
        .with_unit("s")
        .with_callback(move |observer| observer.observe(started.elapsed().as_secs_f64(), &[]))
        .build();
    meter
        .i64_observable_up_down_counter("process.memory.usage")
        .with_description("The amount of physical memory in use.")
        .with_unit("By")
        .with_callback(|observer| {
            if let Some(bytes) = memory() {
                observer.observe(bytes, &[]);
            }
        })
        .build();
    meter
        .f64_observable_counter("process.cpu.time")
        .with_description("Total CPU seconds broken down by different CPU modes.")
        .with_unit("s")
        .with_callback(|observer| {
            for (mode, seconds) in ["user", "system"]
                .into_iter()
                .zip(processor_time().unwrap_or_default())
            {
                observer.observe(seconds, &[KeyValue::new("cpu.mode", mode)]);
            }
        })
        .build();
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn linux_tells_memory_and_processor_time() {
        assert!(memory().unwrap() > 1024 * 1024);
        assert!(processor_time().is_some());
    }
}
