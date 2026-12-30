use super::*;
use Direction::*;
const SPEAKER: Endpoint = Endpoint { id: 8, serial: 111 };
const INSPECT: &str = "id 8, type PipeWire:Interface:Node
  * media.class = \"Audio/Sink\"
  * object.serial = \"111\"";

#[test]
fn filters_streams_and_distinguishes_same_named_devices() {
	let data = serde_json::json!([
		{"id":9,"type":"PipeWire:Interface:Node","info":{"props":{
			"media.class":"Audio/Sink","node.description":"USB\tAudio","object.serial":"200"}}},
		{"id":8,"type":"PipeWire:Interface:Node","info":{"props":{
			"media.class":"Audio/Sink","node.description":"USB Audio","object.serial":111}}},
		{"id":13,"type":"PipeWire:Interface:Node","info":{"props":{
			"media.class":"Audio/Source/Virtual","node.nick":"Headset","object.serial":112}}},
		{"id":24,"type":"PipeWire:Interface:Node","info":{"props":{
			"media.class":"Stream/Output/Audio","object.serial":130}}},
		{"id":30,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Sink"}}}
	])
	.to_string();
	let items = list(data.as_bytes(), Output).unwrap();
	assert_eq!(items.len(), 2);
	assert_eq!(items[0].key, SPEAKER);
	assert_eq!(items[0].label, "#8 · USB Audio");
	assert_eq!(items[1].label, "#9 · USB Audio");
	let items = list(data.as_bytes(), Input).unwrap();
	assert_eq!(items.len(), 1);
	assert_eq!(items[0].label, "Headset");
	assert!(list(b"{}", Output).is_err());
	assert!(list(b"[]", Input).unwrap().is_empty());
}

#[test]
fn no_write_when_a_node_was_replaced_or_the_default_moved() {
	assert_eq!(inspected(INSPECT, Output), Some(SPEAKER));
	for info in [
		INSPECT.replace("111", "123"),
		INSPECT.replace("id 8", "id 12"),
		INSPECT.replace("Audio/Sink", "Audio/Source"),
		String::new(),
	] {
		for change in [Change::Volume(25), Change::Mute(true), Change::Select] {
			let result = write(
				Output,
				Request {
					target: SPEAKER,
					change,
				},
				|args| {
					assert_eq!(args[0], "inspect");
					Ok(info.clone())
				},
			);
			assert!(result.is_err());
		}
	}
}

#[test]
fn output_writes_are_explicit_and_require_matching_readback() {
	for (change, cmd) in [
		(Change::Volume(42), "set-volume 8 42%"),
		(Change::Mute(true), "set-mute 8 1"),
		(Change::Select, "set-default 8"),
	] {
		let mut calls = vec![];
		let request = Request {
			target: SPEAKER,
			change,
		};
		write(Output, request, |args| {
			calls.push(args.join(" "));
			Ok(INSPECT.into())
		})
		.unwrap();
		assert_eq!(calls[1], cmd);
		assert_eq!(
			calls[0],
			if change == Change::Select {
				"inspect 8"
			} else {
				"inspect @DEFAULT_AUDIO_SINK@"
			}
		);
		let mut devices = Devices::default();
		assert!(!request.observed(&devices));
		devices.current = Some(SPEAKER);
		devices.level = Some(Level {
			percent: 42,
			muted: true,
		});
		assert!(request.observed(&devices));
	}
}

#[test]
#[ignore = "scripts/test-audio.sh supplies a missing private PipeWire socket"]
fn service_absent() {
	assert_eq!(std::env::var("PIPEWIRE_REMOTE").unwrap(), "amelie-absent");
	assert!(exchange(Output, None).0.is_none());
	assert!(exchange(Input, None).0.is_none());
}

#[test]
#[ignore = "scripts/test-audio.sh owns the private PipeWire server"]
fn isolated_audio() {
	assert_eq!(
		std::env::var("AMELIE_AUDIO_TEST").unwrap(),
		std::env::var("XDG_RUNTIME_DIR").unwrap()
	);
	for (kind, first, second) in [
		(Output, "Speakers", "Headphones"),
		(Input, "Microphone", "Headset"),
	] {
		let before = read(kind).unwrap();
		assert_eq!(before.items.len(), 2);
		let initial = before.items.iter().find(|d| d.label == first).unwrap().key;
		let other = before.items.iter().find(|d| d.label == second).unwrap().key;
		assert_eq!(before.current, Some(initial), "{kind:?} {before:?}");
		for (target, change) in [
			(other, Change::Select),
			(other, Change::Volume(65)),
			(other, Change::Mute(true)),
			(other, Change::Volume(67)),
			(other, Change::Mute(false)),
			(initial, Change::Select),
			(initial, Change::Volume(60)),
			(initial, Change::Mute(false)),
		] {
			let (state, ok) = exchange(kind, Some(Request { target, change }));
			assert!(ok, "{kind:?} {change:?} {state:?}");
			if change == Change::Volume(67) {
				assert!(state.unwrap().level.unwrap().muted);
			}
		}
	}
}
