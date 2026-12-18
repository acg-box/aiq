#[cfg(unix)] use std::os::unix::fs::OpenOptionsExt as _;
use std::{
	fs::{self, File, OpenOptions, TryLockError},
	io::{Seek as _, SeekFrom, Write as _},
	path::Path,
	process,
};

use crate::{Error, Result, ResultContext};

pub struct ProcessLock {
	file: File,
}
impl ProcessLock {
	pub fn try_acquire(state_root: &Path) -> Result<Option<Self>> {
		fs::create_dir_all(state_root)
			.context(format!("cannot create state root {}", state_root.display()))?;

		let path = state_root.join("active.lock");
		let mut options = OpenOptions::new();

		options.read(true).write(true).create(true);
		#[cfg(unix)]
		options.mode(0o600);

		let mut file =
			options.open(&path).context(format!("cannot open lock {}", path.display()))?;

		match file.try_lock() {
			Ok(()) => {},
			Err(TryLockError::WouldBlock) => return Ok(None),
			Err(TryLockError::Error(error)) => {
				return Err(Error::new(format!("cannot acquire active lock: {error}")));
			},
		}

		file.set_len(0).context("cannot reset process lock")?;
		file.seek(SeekFrom::Start(0)).context("cannot seek process lock")?;

		writeln!(file, "{}", process::id()).context("cannot write process lock owner")?;

		file.sync_data().context("cannot sync process lock")?;

		Ok(Some(Self { file }))
	}
}

impl Drop for ProcessLock {
	fn drop(&mut self) {
		let _ = self.file.unlock();
	}
}

#[cfg(test)]
mod tests {
	use std::{env, fs, process};

	use crate::lock::ProcessLock;

	#[test]
	fn lock_is_nonblocking_and_recovers_on_drop() {
		let root = env::temp_dir().join(format!("aiq-lock-test-{}", process::id()));
		let _ = fs::remove_dir_all(&root);
		let first = ProcessLock::try_acquire(&root).expect("first lock").expect("lock acquired");

		assert!(ProcessLock::try_acquire(&root).expect("contended lock").is_none());

		drop(first);

		assert!(ProcessLock::try_acquire(&root).expect("recovered lock").is_some());

		fs::remove_dir_all(root).expect("remove lock fixture");
	}
}
