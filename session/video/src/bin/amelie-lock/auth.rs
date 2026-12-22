use pam::{Authenticator, Converse};
use std::ffi::{CStr, CString};
use zeroize::Zeroizing;

pub type Secret = Zeroizing<String>;

struct Credentials {
	user: String,
	password: Secret,
}

impl Converse for Credentials {
	fn username(&self) -> &str {
		&self.user
	}
	fn prompt_echo(&mut self, _: &CStr) -> Result<CString, ()> {
		CString::new(self.user.as_str()).map_err(|_| ())
	}
	fn prompt_blind(&mut self, _: &CStr) -> Result<CString, ()> {
		CString::new(self.password.as_str()).map_err(|_| ())
	}
	fn info(&mut self, _: &CStr) {}
	fn error(&mut self, _: &CStr) {}
}

pub fn verify(user: String, password: Secret) -> bool {
	!password.is_empty()
		&& Authenticator::with_handler("system-auth", Credentials { user, password })
			.and_then(|mut auth| auth.authenticate())
			.is_ok()
}
