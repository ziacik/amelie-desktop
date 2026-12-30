//! The installed desktop alone starts the session's polkit listener. Agent
//! metadata comes from its private stdout. Never accept prompts from clients.
use crate::{
	Desktop, Result, State,
	geometry::{Position, Rect},
};
use amelie_desktop::{
	authorization::{self as ui, Choice, Prompt, Stage},
	render_overlay as render,
	screenshot::Bitmap,
};
use calloop::{LoopHandle, channel};
use smithay::{
	backend::{
		allocator::Fourcc,
		renderer::{
			element::{
				Kind,
				memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
			},
			gles::GlesRenderer,
		},
	},
	input::keyboard::Keysym,
	reexports::rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl},
	utils::Transform,
};
use std::{
	io::{BufRead, BufReader, Write},
	process::{ChildStdin, Command, Stdio},
	time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

pub(super) struct Agent {
	input: Option<ChildStdin>,
	last: u32,
	ready_since: Instant,
	prompt: Option<Dialog>,
}

struct Dialog {
	id: u32,
	step: u32,
	stage: Stage,
	multiple: bool,
	bounds: Rect,
	card: MemoryRenderBuffer,
	hover: Vec<(Choice, MemoryRenderBuffer)>,
	dot: Option<MemoryRenderBuffer>,
	count: usize,
	accept_after: Instant,
	waiting: bool,
}

enum Update {
	Card(Dialog),
	Completed(u32),
	Reject(u32, u32),
}

fn bitmap(image: Bitmap) -> MemoryRenderBuffer {
	MemoryRenderBuffer::from_slice(
		&image.pixels,
		Fourcc::Abgr8888,
		image.size,
		1,
		Transform::Normal,
		None,
	)
}

// All typography and rasterization stays off the compositor thread. The only
// part changing on each keystroke is a bounded row of identical dots.
fn paint(line: &str) -> Result<Update> {
	let received = Instant::now();
	let mut fields = line.split('\t');
	let mut field = || fields.next().ok_or("Neúplná žiadosť o overenie.");
	let id = field()?.parse()?;
	let step = field()?.parse()?;
	let stage = match field()? {
		"R" => Stage::Review,
		"P" => Stage::Secret,
		"B" => Stage::Busy,
		"F" => Stage::Retry,
		"X" => Stage::Cancelled,
		"D" => return Ok(Update::Completed(id)),
		_ => return Err("Neznámy stav overenia.".into()),
	};
	let multiple = field()?.parse::<usize>()? > 1 && matches!(stage, Stage::Review | Stage::Retry);
	let prompt = Prompt {
		stage,
		multiple,
		identity: field()?,
		action: field()?,
		message: field()?,
		challenge: field()?,
	};
	if fields.next().is_some() || prompt.action.is_empty() || prompt.identity.is_empty() {
		return Err("Neplatná žiadosť o overenie.".into());
	}
	if !ui::fits(&prompt) {
		return Ok(Update::Reject(id, step));
	}
	let draw = |choice| render(ui::card(&prompt, choice), ui::SIZE).map(bitmap);
	let card = draw(None)?;
	let mut hover = Vec::new();
	for choice in [
		Choice::Cancel,
		Choice::Confirm,
		Choice::Previous,
		Choice::Next,
	] {
		match choice {
			Choice::Next | Choice::Previous if !multiple => continue,
			Choice::Confirm if matches!(stage, Stage::Busy | Stage::Cancelled) => continue,
			_ => hover.push((choice, draw(Some(choice))?)),
		}
	}
	let dot = (stage == Stage::Secret)
		.then(|| render(ui::dot(), ui::DOT))
		.transpose()?
		.map(bitmap);
	Ok(Update::Card(Dialog {
		id,
		step,
		stage,
		multiple,
		card,
		hover,
		dot,
		bounds: Rect::default(),
		count: 0,
		accept_after: received,
		waiting: false,
	}))
}

pub(super) fn start<B: 'static>(handle: &LoopHandle<'static, State<B>>) -> Result<Agent> {
	let exe = std::env::current_exe()?.with_file_name("amelie-polkit");
	let mut command = Command::new(exe);
	command
		.env_remove("DBUS_SYSTEM_BUS_ADDRESS")
		.env_remove("G_DBUS_DEBUG")
		.env_remove("G_MESSAGES_DEBUG")
		.env_remove("POLKIT_DEBUG");
	attach(handle, &mut command)
}

fn attach<B: 'static>(
	handle: &LoopHandle<'static, State<B>>,
	command: &mut Command,
) -> Result<Agent> {
	let (tx, rx) = channel::channel();
	let ready_since = Instant::now();
	let mut child = command
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()?;
	let input = child.stdin.take().unwrap();
	fcntl_setfl(&input, fcntl_getfl(&input)? | OFlags::NONBLOCK)?;
	let output = child.stdout.take().unwrap();
	handle.insert_source(rx, |msg, _, state| match msg {
		channel::Event::Msg(update) => state.desktop.agent_update(update),
		channel::Event::Closed => {
			// Keep intercepting input on unexpected disconnect until Esc.
			if let Some(agent) = &mut state.desktop.agent {
				agent.input = None;
			}
			eprintln!("Systémové overenie nie je dostupné.");
		}
	})?;
	std::thread::Builder::new()
		.name("authorization".into())
		.spawn(move || {
			let mut active = None;
			for line in BufReader::new(output).lines() {
				let Ok(line) = line else { break };
				let Ok(update) = paint(&line) else { break };
				active = match &update {
					Update::Card(d) if d.stage != Stage::Cancelled => Some(d.id),
					_ => None,
				};
				if tx.send(update).is_err() {
					break;
				}
			}
			// A lost authority or helper must not drop a password into the
			// underlying client. Keep a dismissible notice on the same seat.
			if let Some(id) = active
				&& let Ok(notice) = paint(&format!(
					"{id}\t{}\tX\t0\tOverenie nie je dostupné\tpolkit\tSpojenie s overovacou službou sa prerušilo.\t", u32::MAX
				))
			{
				let _ = tx.send(notice);
			}
			drop(tx);
			let _ = child.wait();
		})?;
	Ok(Agent {
		input: Some(input),
		last: 0,
		ready_since,
		prompt: None,
	})
}

impl Agent {
	// Each write fits PIPE_BUF. Refuse further input on backpressure.
	fn send(&mut self, id: u32, step: u32, key: u32) -> bool {
		let mut packet = [0; 12];
		packet[..4].copy_from_slice(&id.to_ne_bytes());
		packet[4..8].copy_from_slice(&step.to_ne_bytes());
		packet[8..].copy_from_slice(&key.to_ne_bytes());
		if self
			.input
			.as_mut()
			.is_some_and(|fd| fd.write_all(&packet).is_ok())
		{
			true
		} else {
			self.input = None;
			false
		}
	}
}

impl Dialog {
	fn hit(&self, p: Position) -> Option<Choice> {
		let at = p - self.bounds.loc;
		ui::hit(at.x, at.y, self.stage, self.multiple)
	}
}

impl Desktop {
	pub(super) fn authorizing(&self) -> bool {
		self.agent.as_ref().is_some_and(|a| a.prompt.is_some())
	}

	fn auth_bounds(&self) -> Option<Rect> {
		let mut rect = self.pointer_screen()?.rect;
		if let Some(stop) = self.cast_stop().filter(|s| rect.overlaps(*s)) {
			rect.size.h = stop.loc.y - rect.loc.y - 8;
		}
		let width = rect.size.w - ui::SIZE.0;
		let height = rect.size.h - ui::SIZE.1;
		if width < 0 || height < 0 {
			return None;
		}
		Some(Rect::new(
			rect.loc + Position::from((width / 2, height / 2)),
			ui::SIZE.into(),
		))
	}

	fn agent_update(&mut self, update: Update) {
		let mut dialog = match update {
			Update::Card(d) => d,
			Update::Completed(id) => {
				if self
					.agent
					.as_ref()
					.and_then(|a| a.prompt.as_ref())
					.is_some_and(|p| p.id == id)
				{
					self.dismiss_auth(false);
				}
				return;
			}
			Update::Reject(id, step) => {
				if let Some(agent) = &mut self.agent {
					agent.send(id, step, 27);
				}
				return;
			}
		};
		let available = self.focused
			&& !self.locked()
			&& self.focus_mode == Some("smithay-focus")
			&& self.exclusive.is_none()
			&& self.launcher.is_none()
			&& !self.launch_focus
			&& self.drag.is_none()
			&& self.selection.is_none()
			&& !self.choosing_cast()
			&& self.capture.picker.is_none()
			&& self.pressed_buttons.is_empty()
			&& !self.seat.get_keyboard().unwrap().is_grabbed()
			&& !self.seat.get_pointer().unwrap().is_grabbed();
		let bounds = self.auth_bounds();
		let Some(agent) = &mut self.agent else { return };
		if let Some(active) = &agent.prompt {
			if active.id != dialog.id {
				agent.send(dialog.id, dialog.step, 27);
				return;
			}
			if dialog.step <= active.step {
				return;
			}
			dialog.bounds = active.bounds;
		} else {
			// A pending paint from an old request must not reopen it after lock.
			if dialog.id <= agent.last {
				return;
			}
			agent.last = dialog.id;
			let Some(bounds) = bounds.filter(|_| {
				available
					&& dialog.stage == Stage::Review
					&& dialog.step == 1
					&& dialog.accept_after >= agent.ready_since
					&& agent.input.is_some()
			}) else {
				agent.send(dialog.id, dialog.step, 27);
				return;
			};
			dialog.bounds = bounds;
		}
		dialog.accept_after = Instant::now() + Duration::from_millis(220);
		agent.prompt = Some(dialog);
		self.super_tap = None;
		self.cancel_capture();
		self.layout();
		self.refresh_pointer();
		self.redraw = true;
	}

	fn dismiss_auth(&mut self, cancel: bool) {
		let Some(agent) = &mut self.agent else { return };
		let Some(dialog) = agent.prompt.take() else {
			return;
		};
		if cancel && dialog.stage != Stage::Cancelled {
			agent.send(dialog.id, dialog.step, 27);
		}
		self.layout();
		self.refresh_pointer();
		self.redraw = true;
	}

	pub(super) fn cancel_authorization(&mut self) {
		if let Some(agent) = &mut self.agent {
			agent.ready_since = Instant::now();
		}
		self.dismiss_auth(true);
	}

	pub(super) fn auth_click(&mut self, location: Position) {
		if let Some(choice) = self
			.agent
			.as_ref()
			.and_then(|a| a.prompt.as_ref())
			.and_then(|p| p.hit(location))
		{
			self.auth_choice(choice);
		}
	}

	fn auth_choice(&mut self, choice: Choice) {
		if choice == Choice::Cancel {
			self.cancel_authorization();
			return;
		}
		let Some(agent) = &mut self.agent else { return };
		let Some(d) = &mut agent.prompt else { return };
		if d.waiting || Instant::now() < d.accept_after {
			return;
		}
		let key = match choice {
			Choice::Previous if d.multiple => 1,
			Choice::Next if d.multiple => 2,
			Choice::Confirm if matches!(d.stage, Stage::Review | Stage::Retry | Stage::Secret) => {
				13
			}
			_ => return,
		};
		d.waiting = true;
		d.count = 0;
		let (id, step) = (d.id, d.step);
		agent.send(id, step, key);
		self.redraw = true;
	}

	pub(super) fn auth_key(&mut self, key: Keysym, ctrl: bool, plain: bool) {
		let Some(agent) = &mut self.agent else { return };
		let Some(d) = &mut agent.prompt else { return };
		let confirm = if d.stage == Stage::Secret {
			plain
		} else {
			ctrl
		};
		match key {
			Keysym::Escape => self.cancel_authorization(),
			Keysym::Left | Keysym::ISO_Left_Tab if d.multiple => self.auth_choice(Choice::Previous),
			Keysym::Right | Keysym::Tab if d.multiple => self.auth_choice(Choice::Next),
			Keysym::Return | Keysym::KP_Enter if confirm => self.auth_choice(Choice::Confirm),
			_ if d.stage == Stage::Secret && !d.waiting && plain => {
				let code = if key == Keysym::BackSpace {
					d.count = d.count.saturating_sub(1);
					8
				} else if let Some(ch) = key.key_char().filter(|c| !c.is_control()) {
					d.count += 1;
					ch as u32
				} else {
					return;
				};
				let (id, step) = (d.id, d.step);
				agent.send(id, step, code);
				self.redraw = true;
			}
			_ => {}
		}
	}

	pub(super) fn auth_elements(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
	) -> Result<Vec<MemoryRenderBufferRenderElement<GlesRenderer>>> {
		let mut elements = Vec::new();
		let Some(d) = self.agent.as_ref().and_then(|a| a.prompt.as_ref()) else {
			return Ok(elements);
		};
		if !viewport.overlaps(d.bounds) {
			return Ok(elements);
		}
		let pos = self
			.seat
			.get_pointer()
			.unwrap()
			.current_location()
			.to_i32_floor();
		let card = d
			.hover
			.iter()
			.find(|(choice, _)| Some(*choice) == d.hit(pos))
			.map_or(&d.card, |(_, b)| b);
		let mut add = |b: &MemoryRenderBuffer, x, y| -> Result<()> {
			let point = d.bounds.loc - viewport.loc + Position::from((x, y));
			elements.push(MemoryRenderBufferRenderElement::from_buffer(
				renderer,
				point.to_physical(1).to_f64(),
				b,
				None,
				None,
				None,
				Kind::Unspecified,
			)?);
			Ok(())
		};
		// Smithay consumes elements front to back.
		if let Some(dot) = &d.dot {
			for i in 0..d.count.min(ui::MAX_DOTS) {
				add(dot, ui::DOT_ORIGIN.0 + 12 * i as i32, ui::DOT_ORIGIN.1)?;
			}
		}
		add(card, 0, 0)?;
		Ok(elements)
	}
}
