//! Fixed, non-D-Bus recipient for the offline document trial. Never resolve a
//! handler from a MIME type or accept a program name from a provider.
use super::{App, installed};
use amelie_actions::{ActionError, DesktopId};
use std::{
	env,
	fs::{self, File, Metadata},
	io::{self, Read},
	os::unix::fs::{MetadataExt, OpenOptionsExt},
	path::PathBuf,
	process::Command,
	time::Instant,
};

pub const READER: &str = "Ukážkový čítač";
pub const ID: &str = "org.amelie.RecentSample";

pub fn entry_text() -> io::Result<String> {
	let exe = env::current_exe()?
		.into_os_string()
		.into_string()
		.map_err(|_| io::ErrorKind::InvalidData)?;
	if !exe
		.chars()
		.all(|c| c.is_alphanumeric() || "/_-.+ ".contains(c))
	{
		return Err(io::ErrorKind::InvalidData.into());
	}
	Ok(format!(
		"[Desktop Entry]\nType=Application\nName={READER}\nExec=\"{exe}\" sample-reader\nOnlyShowIn=X-Amelie;\n"
	))
}

#[derive(Eq, PartialEq)]
struct Stamp(u64, u64, i64, i64);

impl From<Metadata> for Stamp {
	fn from(m: Metadata) -> Self {
		Self(m.dev(), m.ino(), m.ctime(), m.ctime_nsec())
	}
}

#[derive(Eq, PartialEq)]
pub struct Reader {
	file: Stamp,
	executable: Stamp,
	pub app: DesktopId,
}

impl Reader {
	#[cfg(test)]
	pub fn unavailable() -> Self {
		Self {
			file: Stamp(0, 0, 0, 0),
			executable: Stamp(0, 0, 0, 0),
			app: DesktopId::new("org.amelie.RecentSample.desktop").unwrap(),
		}
	}

	pub fn current() -> Result<Self, ActionError> {
		let apps = installed();
		let entry = apps
			.iter()
			.find(|app| app.id == ID)
			.ok_or(ActionError::MissingApp)?;
		Self::verify(entry)
	}

	fn verify(entry: &App) -> Result<Self, ActionError> {
		let home = env::var_os("XDG_DATA_HOME")
			.map(PathBuf::from)
			.ok_or(ActionError::MissingApp)?;
		if entry.id != ID
			|| entry.name != READER
			|| entry.dbus
			|| entry.path != home.join("applications").join(format!("{ID}.desktop"))
		{
			return Err(ActionError::Denied);
		}
		let check = || -> io::Result<(Stamp, Stamp)> {
			let f = File::options()
				.read(true)
				.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
				.open(&entry.path)?;
			let m = f.metadata()?;
			let mut text = String::new();
			if !m.is_file() || m.nlink() != 1 || m.len() > 4096 {
				return Err(io::ErrorKind::InvalidData.into());
			}
			f.take(4097).read_to_string(&mut text)?;
			let exe = env::current_exe()?;
			let active = Stamp::from(fs::metadata("/proc/self/exe")?);
			if text != entry_text()? || Stamp::from(fs::symlink_metadata(&exe)?) != active {
				return Err(io::ErrorKind::InvalidData.into());
			}
			Ok((m.into(), active))
		};
		let (file, executable) = check().map_err(|_| ActionError::Denied)?;
		Ok(Self {
			file,
			executable,
			app: entry.desktop_id()?,
		})
	}

	pub(super) fn receive(
		self,
		entry: &App,
		document: File,
		expires: Instant,
	) -> Result<(), ActionError> {
		if Self::verify(entry)? != self {
			return Err(ActionError::Denied);
		}
		// Pass the checked entry from memory. GIO must not reopen an editable
		// desktop file, choose another handler, or expand the document name.
		let text = entry_text().map_err(|_| ActionError::Denied)?;
		if Instant::now() >= expires {
			return Err(ActionError::TimedOut);
		}
		let status = Command::new("/usr/bin/python3")
			.args(["-I", "-c", include_str!("sample.py"), &text])
			.stdin(document)
			.status()
			.map_err(|_| ActionError::LauncherUnavailable)?;
		if !status.success() {
			return Err(ActionError::LaunchFailed);
		}
		Ok(())
	}
}
