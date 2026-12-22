use crate::Result;
use std::{
	io,
	os::fd::{AsRawFd, OwnedFd},
	ptr,
};
use wayland_client::Connection;
pub fn wait(conn: &Connection, wake: &OwnedFd, timeout: i32) -> Result<()> {
	let Some(guard) = conn.prepare_read() else {
		return Ok(());
	};
	let readable = |fd| libc::pollfd {
		fd,
		events: libc::POLLIN,
		revents: 0,
	};
	let mut fds = [
		readable(guard.connection_fd().as_raw_fd()),
		readable(wake.as_raw_fd()),
	];
	// poll borrows both descriptors; dropping the guard cancels a pending read.
	let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
	if ready < 0 {
		let e = io::Error::last_os_error();
		if e.kind() != io::ErrorKind::Interrupted {
			return Err(e.into());
		}
		return Ok(());
	}
	if fds[1].revents != 0 {
		let mut n = 0u64;
		unsafe {
			libc::read(wake.as_raw_fd(), ptr::from_mut(&mut n).cast(), 8);
		}
	}
	if fds[0].revents != 0 {
		guard.read()?;
	}
	Ok(())
}
