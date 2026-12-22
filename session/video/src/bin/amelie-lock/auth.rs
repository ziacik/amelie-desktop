use pam_sys::{
	PamConversation, PamFlag, PamMessage, PamMessageStyle as Style, PamResponse,
	PamReturnCode as Code, raw,
};
use std::{
	ffi::{CString, c_int, c_void},
	ptr,
};
use zeroize::Zeroizing;

pub type Secret = Zeroizing<String>;

extern "C" fn conversation(
	count: c_int,
	messages: *mut *mut PamMessage,
	out: *mut *mut PamResponse,
	data: *mut c_void,
) -> c_int {
	if !(1..=32).contains(&count) || messages.is_null() || out.is_null() || data.is_null() {
		return Code::CONV_ERR as c_int;
	}
	// Linux PAM supplies an array of message pointers. Only one hidden
	// prompt is supported. Never echo the password to a visible prompt.
	unsafe {
		let mut prompt = None;
		for (index, &msg) in std::slice::from_raw_parts(messages, count as usize)
			.iter()
			.enumerate()
		{
			if msg.is_null() {
				return Code::CONV_ERR as c_int;
			}
			match (*msg).msg_style {
				n if n == Style::PROMPT_ECHO_OFF as c_int && prompt.is_none() => {
					prompt = Some(index)
				}
				n if n == Style::ERROR_MSG as c_int || n == Style::TEXT_INFO as c_int => (),
				_ => return Code::CONV_ERR as c_int,
			}
		}
		// PAM takes ownership and frees these with libc free().
		let responses =
			libc::calloc(count as usize, size_of::<PamResponse>()).cast::<PamResponse>();
		if responses.is_null() {
			return Code::BUF_ERR as c_int;
		}
		if let Some(index) = prompt {
			let reply = libc::strdup(data.cast());
			if reply.is_null() {
				libc::free(responses.cast());
				return Code::BUF_ERR as c_int;
			}
			(*responses.add(index)).resp = reply;
		}
		*out = responses;
	}
	Code::SUCCESS as c_int
}

pub fn verify(user: String, mut password: Secret) -> bool {
	if password.is_empty() || password.contains('\0') {
		return false;
	}
	let Ok(user) = CString::new(user) else {
		return false;
	};
	password.push('\0');
	let conv = PamConversation {
		conv: Some(conversation),
		data_ptr: password.as_ptr().cast_mut().cast(),
	};
	let mut handle = ptr::null();
	// Credentials outlive the entire synchronous PAM transaction. Pin the
	// account at pam_start, including for modules that never prompt for it.
	unsafe {
		let start = raw::pam_start(c"system-auth".as_ptr(), user.as_ptr(), &conv, &mut handle);
		if start != 0 || handle.is_null() {
			return false;
		}
		let handle = handle.cast_mut();
		let mut status = raw::pam_authenticate(handle, PamFlag::DISALLOW_NULL_AUTHTOK as c_int);
		if status == 0 {
			status = raw::pam_acct_mgmt(handle, 0);
		}
		let end = raw::pam_end(handle, status);
		#[cfg(test)]
		eprintln!("PAM status {status}, end {end}");
		status == 0 && end == 0
	}
}
#[test]
#[ignore = "only run with the isolated pam_wrapper database"]
fn private_pam_stack() {
	assert_eq!(std::env::var("PAM_WRAPPER").as_deref(), Ok("1"));
	let user = uzers::get_user_by_uid(uzers::get_current_uid()).unwrap();
	let name = user.name().to_str().unwrap();
	assert!(!verify(name.into(), Secret::new("wrong".into())));
	assert!(verify(name.into(), Secret::new("amelietest".into())));
}
