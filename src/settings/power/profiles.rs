//! Read the profile service without activating it. A click is valid only on
//! the same service, for the same set of choices and the same active profile.
use super::{Profile, Profiles, Status};
use crate::settings::bus::{Failure, Properties, Result, Service, value};
use std::time::Duration;
use zbus::zvariant::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Api {
	name: &'static str,
	path: &'static str,
}

pub(super) const CURRENT: Api = Api {
	name: "org.freedesktop.UPower.PowerProfiles",
	path: "/org/freedesktop/UPower/PowerProfiles",
};
pub(super) const LEGACY: Api = Api {
	name: "net.hadess.PowerProfiles",
	path: "/net/hadess/PowerProfiles",
};
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

fn profile(name: &str) -> Option<Profile> {
	Profile::ALL.into_iter().find(|p| p.name() == name)
}

fn parse(api: Api, owner: String, data: &Properties) -> Result<Profiles> {
	let available: Vec<Properties> = value(data, "Profiles").ok_or(Failure::Failed)?;
	let active = value::<String>(data, "ActiveProfile")
		.and_then(|id| profile(&id))
		.ok_or(Failure::Changed)?;
	let choices: Vec<_> = Profile::ALL
		.into_iter()
		.filter(|p| {
			available
				.iter()
				.any(|entry| value::<String>(entry, "Profile").as_deref() == Some(p.name()))
		})
		.collect();
	if !choices.contains(&active) {
		return Err(Failure::Changed);
	}
	let detail = |key| value::<String>(data, key).unwrap_or_default();
	let status = match detail("PerformanceDegraded").as_str() {
		"high-operating-temperature" => Status::Temperature,
		"lap-detected" => Status::Lap,
		"" if !detail("PerformanceInhibited").is_empty() => Status::Inhibited,
		"" => Status::Normal,
		_ => Status::Reduced,
	};
	let held = value::<Vec<Properties>>(data, "ActiveProfileHolds").is_some_and(|v| !v.is_empty());
	Ok(Profiles {
		api,
		owner,
		active,
		choices,
		status,
		held,
	})
}

async fn read(service: &Service, api: Api) -> Result<Profiles> {
	let fields = service
		.call(api.path, PROPERTIES, "GetAll", &(api.name,))
		.await?;
	service.verify().await?;
	parse(api, service.owner.clone(), &fields)
}

pub(super) async fn observe() -> Result<Profiles> {
	let (service, api) = match Service::connect(CURRENT.name).await {
		Ok(service) => (service, CURRENT),
		Err(Failure::Unavailable) => (Service::connect(LEGACY.name).await?, LEGACY),
		Err(error) => return Err(error),
	};
	read(&service, api).await
}

pub(super) async fn switch(before: &Profiles, target: Profile) -> Result<Profiles> {
	let api = before.api;
	let service = Service::connect(api.name).await?;
	if service.owner != before.owner
		|| !before.enabled(target)
		|| read(&service, api).await? != *before
	{
		return Err(Failure::Changed);
	}
	if before.active != target {
		service
			.call::<_, ()>(
				api.path,
				PROPERTIES,
				"Set",
				&(api.name, "ActiveProfile", Value::from(target.name())),
			)
			.await?;
	}
	for i in 0..10 {
		if i > 0 {
			tokio::time::sleep(Duration::from_millis(150)).await;
		}
		let observed = read(&service, api).await?;
		if observed.active == target {
			return Ok(observed);
		}
		if !observed.enabled(target) {
			return Err(Failure::Changed);
		}
	}
	Err(Failure::Timeout)
}

pub(super) async fn sample(
	change: Option<(Profiles, Profile)>,
) -> (Result<Profiles>, Option<Failure>) {
	let failure = if let Some((before, target)) = change {
		match tokio::time::timeout(Duration::from_secs(8), switch(&before, target)).await {
			Ok(Ok(confirmed)) => return (Ok(confirmed), None),
			Ok(Err(e)) => Some(e),
			Err(_) => Some(Failure::Timeout),
		}
	} else {
		None
	};
	// Even a refused or timed-out change may race another client's update.
	let observed = tokio::time::timeout(Duration::from_secs(3), observe())
		.await
		.unwrap_or(Err(Failure::Timeout));
	(observed, failure)
}
