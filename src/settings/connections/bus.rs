//! Resolve one service owner. A restart cannot redirect a pending request.
use serde::{Serialize, de::DeserializeOwned};
use std::collections::HashMap;
pub(super) use zbus::zvariant::OwnedObjectPath as Path;
use zbus::{
	Connection,
	zvariant::{DynamicType, OwnedValue, Type, Value},
};

pub(super) type Properties = HashMap<String, OwnedValue>;
pub(super) type Objects = HashMap<Path, HashMap<String, Properties>>;
pub(super) type Result<T> = std::result::Result<T, Failure>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
	Unavailable,
	Denied,
	Changed,
	Failed,
	Timeout,
	Cancelled,
	Portal,
	Encoder,
	ReceiverLost,
	Projection,
}

impl From<zbus::Error> for Failure {
	fn from(error: zbus::Error) -> Self {
		if let zbus::Error::MethodError(name, ..) = &error {
			return match name.as_str().rsplit('.').next() {
				Some(
					"AccessDenied"
					| "NotAuthorized"
					| "PermissionDenied"
					| "NotAllowed"
					| "AuthFailed"
					| "AuthenticationRejected"
					| "Rejected",
				) => Self::Denied,
				Some("NameHasNoOwner" | "ServiceUnknown" | "NotReady") => Self::Unavailable,
				Some("UnknownObject" | "UnknownConnection" | "DoesNotExist") => Self::Changed,
				Some("Timeout" | "NoReply" | "AuthenticationTimeout") => Self::Timeout,
				Some("Canceled" | "AuthenticationCanceled") => Self::Cancelled,
				_ => Self::Failed,
			};
		}
		Self::Failed
	}
}

#[derive(Clone, Debug)]
pub(super) struct Service {
	pub bus: Connection,
	pub owner: String,
	name: &'static str,
}

impl Service {
	pub async fn connect(name: &'static str) -> Result<Self> {
		let bus = Connection::system()
			.await
			.map_err(|_| Failure::Unavailable)?;
		let owner = Self::resolve(&bus, name).await?;
		Ok(Self { bus, owner, name })
	}

	async fn resolve(bus: &Connection, name: &str) -> Result<String> {
		Ok(bus
			.call_method(
				Some("org.freedesktop.DBus"),
				"/org/freedesktop/DBus",
				Some("org.freedesktop.DBus"),
				"GetNameOwner",
				&(name,),
			)
			.await?
			.body()
			.deserialize()?)
	}

	pub async fn verify(&self) -> Result<()> {
		if Self::resolve(&self.bus, self.name).await? != self.owner {
			return Err(Failure::Changed);
		}
		Ok(())
	}

	pub async fn call<B: Serialize + DynamicType, R: DeserializeOwned + Type>(
		&self,
		path: &str,
		interface: &str,
		method: &str,
		args: &B,
	) -> Result<R> {
		let reply = self
			.bus
			.call_method(
				Some(self.owner.as_str()),
				path,
				Some(interface),
				method,
				args,
			)
			.await?;
		Ok(reply.body().deserialize()?)
	}

	pub async fn objects(&self, root: &str) -> Result<Objects> {
		self.call(
			root,
			"org.freedesktop.DBus.ObjectManager",
			"GetManagedObjects",
			&(),
		)
		.await
	}

	pub async fn wait_for(
		&self,
		root: &str,
		check: impl Fn(&Objects) -> Option<bool>,
	) -> Result<()> {
		// The method reply can precede the change. Never mark a row active
		// without observing the new state on the same service.
		for _ in 0..24 {
			if check(&self.objects(root).await?).ok_or(Failure::Changed)? {
				return Ok(());
			}
			tokio::time::sleep(std::time::Duration::from_millis(250)).await;
		}
		Err(Failure::Timeout)
	}

	pub async fn set(&self, path: &str, interface: &str, field: &str, enabled: bool) -> Result<()> {
		self.call(
			path,
			"org.freedesktop.DBus.Properties",
			"Set",
			&(interface, field, Value::from(enabled)),
		)
		.await
	}
}

pub(super) fn value<T: TryFrom<OwnedValue>>(fields: &Properties, key: &str) -> Option<T> {
	fields.get(key)?.try_clone().ok()?.try_into().ok()
}

// Reject invisible overrides in names from nearby devices. Never resolve a
// device by display text, including after shortening it for a row.
pub(super) fn label(name: &str) -> Option<String> {
	if name.trim().is_empty() || name.chars().any(|c| {
		c.is_control() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
	}) {
		return None;
	}
	Some(name.chars().take(128).collect())
}
