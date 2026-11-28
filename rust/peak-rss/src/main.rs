use std::env;
use std::process::{Command, ExitCode, Stdio};

fn peak_rss_kilobytes(process_id: u32) -> std::io::Result<i64> {
    let mut status = 0;
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: wait4 writes a full rusage into the zeroed buffer for our own child process.
    let reaped = unsafe {
        libc::wait4(
            process_id as libc::pid_t,
            &mut status,
            0,
            usage.as_mut_ptr(),
        )
    };
    if reaped < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: wait4 succeeded, so the kernel filled the structure.
    Ok(unsafe { usage.assume_init() }.ru_maxrss)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let Some((program, rest)) = arguments.split_first() else {
        eprintln!("usage: peak-rss <command> [arguments...]");
        return ExitCode::from(2);
    };
    let child = match Command::new(program)
        .args(rest)
        .stdout(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            eprintln!("peak-rss: {program}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match peak_rss_kilobytes(child.id()) {
        Ok(kilobytes) => {
            println!("{kilobytes}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("peak-rss: {error}");
            ExitCode::FAILURE
        }
    }
}
