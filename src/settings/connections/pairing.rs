//! A non-default, one-device BlueZ agent. Nothing on the compositor or a
//! model can answer the challenge. Resolve a reply at most once in Settings.
use super::{
	bluetooth::{self, DEVICE, Device},
	bus::{Failure, Path, Result as ServiceResult, Service},
};
use futures::{
	channel::oneshot,
	future::{Either, select},
};
use std::{
	sync::{Arc, Mutex},
	time::Duration,
};
use zbus::{message::Header, zvariant::ObjectPath};

const MANAGER: &str = "org.bluez.AgentManager1";
const PATH: &str = "/org/amelie/Settings/Pair";

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Kind {
	Compare(String),
	Authorize,
	Display(String),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Prompt {
	pub serial: u64,
	pub kind: Kind,
}

#[derive(Default)]
struct State {
	serial: u64,
	prompt: Option<Prompt>,
	answer: Option<oneshot::Sender<()>>,
	closed: bool,
}

type Shared = Arc<Mutex<State>>;

impl State {
	fn replace(&mut self, kind: Kind) -> Result<()> {
		if self.closed || self.answer.is_some() {
			return Err(reject());
		}
		self.serial += 1;
		self.prompt = Some(Prompt {
			serial: self.serial,
			kind,
		});
		Ok(())
	}

	fn clear(&mut self) {
		self.answer = None;
		self.prompt = None;
	}
}

pub(super) struct Session {
	pub device: Device,
	pub shown: Option<Prompt>,
	shared: Shared,
	stop: Option<oneshot::Sender<()>>,
}

pub(super) struct Driver {
	shared: Shared,
	stop: oneshot::Receiver<()>,
}

impl Session {
	pub fn start(device: Device) -> (Self, Driver) {
		let (tx, rx) = oneshot::channel();
		let shared = Shared::default();
		(
			Self {
				device,
				shown: None,
				shared: shared.clone(),
				stop: Some(tx),
			},
			Driver { shared, stop: rx },
		)
	}

	pub fn refresh(&mut self) -> bool {
		let current = self.shared.lock().unwrap().prompt.clone();
		let changed = current != self.shown;
		self.shown = current;
		changed
	}

	pub fn accept(&mut self, serial: u64) {
		let mut state = self.shared.lock().unwrap();
		if state.closed
			|| self.shown != state.prompt
			|| self.shown.as_ref().is_none_or(|p| p.serial != serial)
		{
			return;
		}
		if let Some(answer) = state.answer.take() {
			self.shown = None;
			state.prompt = None;
			let _ = answer.send(());
		}
	}

	pub fn cancel(&mut self) {
		let mut state = self.shared.lock().unwrap();
		state.closed = true;
		state.clear();
		self.shown = None;
		if let Some(stop) = self.stop.take() {
			let _ = stop.send(());
		}
	}
}

impl Drop for Session {
	fn drop(&mut self) {
		self.cancel();
	}
}

impl Drop for Driver {
	fn drop(&mut self) {
		let mut state = self.shared.lock().unwrap();
		state.closed = true;
		state.clear();
	}
}

impl Driver {
	pub async fn run(mut self, parent: &Service, device: &Device) -> ServiceResult<()> {
		let service = bluetooth::fresh(parent).await?;
		let agent = Agent {
			owner: service.owner.clone(),
			device: device.path.clone(),
			shared: self.shared.clone(),
		};
		service.bus.object_server().at(PATH, agent).await?;
		let path = ObjectPath::try_from(PATH).unwrap();
		let (): () = service
			.call(
				"/org/bluez",
				MANAGER,
				"RegisterAgent",
				&(&path, "DisplayYesNo"),
			)
			.await?;
		let outcome = self.request(&service, device).await;
		self.shared.lock().unwrap().clear();
		let _: ServiceResult<()> = service
			.call("/org/bluez", MANAGER, "UnregisterAgent", &(path,))
			.await;
		outcome
	}

	async fn request(&mut self, service: &Service, device: &Device) -> ServiceResult<()> {
		let expected = super::Action::Bluetooth(bluetooth::Command::Device(
			device.clone(),
			bluetooth::Intent::Pair,
		));
		if !bluetooth::read(service).await?.contains(&expected) {
			return Err(Failure::Changed);
		}
		if self.shared.lock().unwrap().closed {
			return Err(Failure::Cancelled);
		}
		let pair = service.call::<_, ()>(device.path.as_str(), DEVICE, "Pair", &());
		let result = select(
			&mut self.stop,
			Box::pin(tokio::time::timeout(Duration::from_secs(28), pair)),
		)
		.await;
		let failure = match result {
			Either::Right((Ok(result), _)) => return result,
			Either::Right((Err(_), _)) => Failure::Timeout,
			Either::Left(_) => Failure::Cancelled,
		};
		let _: ServiceResult<()> = service
			.call(device.path.as_str(), DEVICE, "CancelPairing", &())
			.await;
		Err(failure)
	}
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Error {
	Rejected(String),
	Canceled(String),
	#[zbus(error)]
	ZBus(zbus::Error),
}

type Result<T> = std::result::Result<T, Error>;

fn reject() -> Error {
	Error::Rejected("Not authorized".to_owned())
}

fn number(n: u32) -> Result<String> {
	if n > 999_999 {
		return Err(reject());
	}
	Ok(format!("{n:06}"))
}

struct Agent {
	owner: String,
	device: Path,
	shared: Shared,
}

impl Agent {
	fn sender(&self, header: &Header<'_>) -> Result<()> {
		if header.sender().map(|name| name.as_str()) != Some(self.owner.as_str()) {
			return Err(reject());
		}
		Ok(())
	}

	fn check(&self, header: &Header<'_>, device: &Path) -> Result<()> {
		self.sender(header)?;
		if device != &self.device {
			return Err(reject());
		}
		Ok(())
	}

	async fn ask(&self, kind: Kind) -> Result<()> {
		let (tx, rx) = oneshot::channel();
		{
			let mut state = self.shared.lock().unwrap();
			state.replace(kind)?;
			state.answer = Some(tx);
		}
		rx.await
			.map_err(|_| Error::Canceled("Cancelled".to_owned()))
	}
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
	async fn request_confirmation(
		&self,
		device: Path,
		key: u32,
		#[zbus(header)] header: Header<'_>,
	) -> Result<()> {
		self.check(&header, &device)?;
		self.ask(Kind::Compare(number(key)?)).await
	}

	async fn request_authorization(
		&self,
		device: Path,
		#[zbus(header)] header: Header<'_>,
	) -> Result<()> {
		self.check(&header, &device)?;
		self.ask(Kind::Authorize).await
	}

	fn display_passkey(
		&self,
		device: Path,
		key: u32,
		_entered: u16,
		#[zbus(header)] header: Header<'_>,
	) -> Result<()> {
		self.check(&header, &device)?;
		self.shared
			.lock()
			.unwrap()
			.replace(Kind::Display(number(key)?))
	}

	fn display_pin_code(
		&self,
		device: Path,
		code: String,
		#[zbus(header)] header: Header<'_>,
	) -> Result<()> {
		self.check(&header, &device)?;
		if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
			return Err(reject());
		}
		self.shared.lock().unwrap().replace(Kind::Display(code))
	}

	fn request_pin_code(&self, _device: Path) -> Result<String> {
		Err(reject())
	}
	fn request_passkey(&self, _device: Path) -> Result<u32> {
		Err(reject())
	}
	fn authorize_service(&self, _device: Path, _uuid: String) -> Result<()> {
		Err(reject())
	}

	fn cancel(&self, #[zbus(header)] header: Header<'_>) -> Result<()> {
		self.sender(&header)?;
		self.shared.lock().unwrap().clear();
		Ok(())
	}

	fn release(&self, #[zbus(header)] header: Header<'_>) -> Result<()> {
		self.sender(&header)?;
		let mut state = self.shared.lock().unwrap();
		state.closed = true;
		state.clear();
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_the_owning_daemon_can_display_a_valid_number_or_cancel_it() {
		let agent = Agent {
			owner: ":1.31".into(),
			device: Path::try_from("/device").unwrap(),
			shared: Shared::default(),
		};
		let call = |sender| {
			zbus::Message::method_call(PATH, "DisplayPasskey")
				.unwrap()
				.sender(sender)
				.unwrap()
				.build(&())
				.unwrap()
		};
		let legit = call(":1.31");
		let other = call(":1.13");
		let show = |n, message: &zbus::Message| {
			agent.display_passkey(agent.device.clone(), n, 0, message.header())
		};
		assert!(show(12, &other).is_err());
		assert!(show(1_000_000, &legit).is_err());
		assert!(agent.shared.lock().unwrap().prompt.is_none());
		show(12, &legit).unwrap();
		assert!(agent.cancel(other.header()).is_err());
		assert!(
			matches!(&agent.shared.lock().unwrap().prompt,Some(Prompt { kind: Kind::Display(code), ..}) if code=="000012")
		);
		agent.cancel(legit.header()).unwrap();
		assert!(agent.shared.lock().unwrap().prompt.is_none());
		agent.release(legit.header()).unwrap();
		assert!(show(12, &legit).is_err());
	}
}
