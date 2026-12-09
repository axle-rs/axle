use std::os::windows::io::RawHandle;
use std::sync::OnceLock;

use win32job::{ExtendedLimitInfo, Job};

static PERSISTENT: OnceLock<Option<Job>> = OnceLock::new();

pub(crate) fn hold(process: RawHandle) {
    let job = PERSISTENT.get_or_init(|| {
        let mut limits = ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        Job::create_with_limit_info(&limits).ok()
    });
    if let Some(job) = job {
        let _ = job.assign_process(process.addr().cast_signed());
    }
}
