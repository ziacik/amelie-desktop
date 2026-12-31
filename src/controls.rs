//! Shared controls with surface-owned focus order and independent hover feedback.
mod binding;

use crate::theme::{self, Type};
use binding::{Binding, KeyHandler};
use iced::{
	Alignment::Center,
	Color, Element, Fill, Theme, border,
	keyboard::key::Named,
	widget::{
		button, column, container, mouse_area, row, slider, space, text, text_input, toggler,
	},
};

#[derive(Clone, Copy, Default)]
pub struct State {
	pub focused: bool,
	/// None while outside the target, otherwise the progress of the hover fade.
	pub hover: Option<f32>,
	pub invalid: bool,
	pub disabled: bool,
}

impl State {
	fn fill(self) -> Color {
		theme::hover_fill(self.hover.unwrap_or(0.))
	}

	fn border(self, t: &Theme) -> iced::Border {
		let edge = border::rounded(theme::BUTTON_RADIUS);
		if self.focused {
			edge.color(t.palette().primary).width(theme::OUTLINE)
		} else if self.invalid {
			edge.color(theme::ERROR).width(theme::OUTLINE)
		} else {
			edge
		}
	}

	fn label<M: 'static>(self, label: &'static str) -> Element<'static, M> {
		Type::Panel
			.label(label, self.hover.is_some())
			.font(if self.focused {
				theme::BOLD
			} else {
				theme::REGULAR
			})
			.color(if self.disabled {
				theme::SECONDARY
			} else {
				theme::TEXT
			})
			.into()
	}
}

/// The owning surface updates its focus on pointer press, and uses the same
/// focus target when navigating with Tab. Native text editing stays in Iced.
pub struct Control<M> {
	state: State,
	surface_keys: bool,
	focus: M,
	enter: M,
	leave: M,
}

enum Field<M> {
	Text,
	Password(M),
	Query(bool),
}

fn activate<M: Clone>(key: Named, repeat: bool, action: &M) -> Option<M> {
	(!repeat && matches!(key, Named::Enter | Named::Space)).then(|| action.clone())
}

impl<M: Clone + 'static> Control<M> {
	pub fn new(mut state: State, focus: M, enter: M, leave: M) -> Self {
		if state.disabled {
			state.focused = false;
			state.hover = None;
		}
		Self {
			state,
			surface_keys: false,
			focus,
			enter,
			leave,
		}
	}

	/// Let the surface handle batched keys against its latest focus. Preserve
	/// pointer bindings and the visible keyboard outline.
	pub fn surface_keys(mut self) -> Self {
		self.surface_keys = true;
		self
	}

	fn bind(
		self,
		content: Element<'static, M>,
		key: Option<binding::KeyHandler<M>>,
	) -> Element<'static, M> {
		let bound = Element::new(Binding {
			content,
			focus: (!self.state.disabled).then_some(self.focus),
			// Only actions opt out of widget key routing. Native text fields
			// must still receive edits when a surface handles Tab and arrows.
			focused: self.state.focused
				&& !(self.surface_keys && matches!(key, Some(KeyHandler::Action(_)))),
			key,
		});
		mouse_area(bound)
			.on_enter(self.enter)
			.on_exit(self.leave)
			.into()
	}

	fn action(
		self,
		content: Element<'static, M>,
		action: M,
		primary: bool,
		key: impl Fn(Named, bool) -> Option<M> + 'static,
	) -> Element<'static, M> {
		let state = self.state;
		let target = button(container(content).center_y(Fill).width(Fill))
			.padding([0., theme::INSET])
			.height(theme::BUTTON_HEIGHT)
			.width(Fill)
			.on_press_maybe((!state.disabled).then_some(action))
			.style(move |t: &Theme, status| {
				let mut edge = state.border(t);
				let fill = if status == button::Status::Pressed {
					edge = edge.width(theme::OUTLINE).color(theme::TEXT);
					theme::KEY
				} else if primary && !state.disabled && state.hover.is_none() && !state.focused {
					t.palette().primary
				} else {
					state.fill()
				};
				button::Style {
					background: Some(fill.into()),
					border: edge,
					text_color: if state.disabled {
						theme::SECONDARY
					} else if fill == t.palette().primary {
						theme::ON_ACCENT
					} else {
						theme::TEXT
					},
					..Default::default()
				}
			});
		self.bind(target.into(), Some(KeyHandler::Action(Box::new(key))))
	}

	pub fn button(self, label: &'static str, action: M, primary: bool) -> Element<'static, M> {
		let state = self.state;
		let label = Type::Action
			.label(label, state.hover.is_some())
			.font(if state.focused || primary {
				theme::BOLD
			} else {
				theme::REGULAR
			})
			.width(Fill)
			.align_x(Center);
		self.action(label.into(), action.clone(), primary, move |key, repeat| {
			activate(key, repeat, &action)
		})
	}

	pub fn input(
		self,
		id: &'static str,
		placeholder: &str,
		value: &str,
		edit: impl Fn(String) -> M + 'static,
	) -> Element<'static, M> {
		self.field(id, placeholder, value, edit, Field::Text, None)
	}

	pub fn password(
		self,
		id: &'static str,
		placeholder: &str,
		value: &str,
		edit: impl Fn(String) -> M + 'static,
		submit: M,
	) -> Element<'static, M> {
		self.field(id, placeholder, value, edit, Field::Password(submit), None)
	}

	/// A Focus query lives directly on the surface, beside the selection.
	pub fn query(
		self,
		id: &'static str,
		placeholder: &str,
		value: &str,
		edit: impl Fn(String) -> M + 'static,
		attached: bool,
		shortcut: impl Fn(&iced::keyboard::Event) -> Option<M> + 'static,
	) -> Element<'static, M> {
		self.field(
			id,
			placeholder,
			value,
			edit,
			Field::Query(attached),
			Some(KeyHandler::Query {
				id,
				shortcut: Box::new(shortcut),
			}),
		)
	}

	fn field(
		self,
		id: &'static str,
		placeholder: &str,
		value: &str,
		edit: impl Fn(String) -> M + 'static,
		field: Field<M>,
		key: Option<KeyHandler<M>>,
	) -> Element<'static, M> {
		let state = self.state;
		let query = matches!(field, Field::Query(_));
		let role = match field {
			Field::Text | Field::Password(_) => Type::Panel,
			Field::Query(true) => Type::QueryWithSelection,
			Field::Query(false) => Type::Query,
		};
		let (size, height, face) = role.metrics();
		let input = text_input(placeholder, value)
			.id(id)
			.on_input_maybe((!state.disabled).then_some(edit))
			.font(if state.focused && !query {
				theme::BOLD
			} else {
				face
			})
			.size(size)
			.line_height(text::LineHeight::Absolute(height.into()))
			.padding([
				(theme::BUTTON_HEIGHT - height as f32) / 2.,
				if query { 0. } else { theme::INSET },
			])
			.style(move |t: &Theme, _| text_input::Style {
				background: if query { theme::SURFACE } else { state.fill() }.into(),
				border: if query {
					Default::default()
				} else {
					state.border(t)
				},
				icon: theme::SECONDARY,
				placeholder: theme::SECONDARY,
				value: theme::TEXT,
				selection: theme::KEY,
			});
		let input = match field {
			Field::Password(submit) => input
				.secure(true)
				.on_submit_maybe((!state.disabled).then_some(submit)),
			_ => input,
		};
		self.bind(input.into(), key)
	}

	pub fn switch(self, label: &'static str, on: bool, toggle: M) -> Element<'static, M> {
		let indicator = toggler(on)
			.size(theme::GROUP)
			.style(move |t: &Theme, status| {
				let (track, knob) = if on {
					(t.palette().primary, theme::ON_ACCENT)
				} else {
					(theme::DIVIDER, theme::TEXT)
				};
				toggler::Style {
					background: track.into(),
					foreground: knob.into(),
					..toggler::default(t, status)
				}
			});
		let content = row![self.state.label(label), space().width(Fill), indicator].align_y(Center);
		self.action(content.into(), toggle.clone(), false, move |key, repeat| {
			activate(key, repeat, &toggle)
		})
	}

	pub fn slider(
		self,
		label: &'static str,
		value: u8,
		change: impl Fn(u8) -> M + Copy + 'static,
	) -> Element<'static, M> {
		let label = self.state.label(label);
		self.slider_with(label, value, change)
	}

	pub fn slider_with(
		self,
		label: Element<'static, M>,
		value: u8,
		change: impl Fn(u8) -> M + Copy + 'static,
	) -> Element<'static, M> {
		let state = self.state;
		let value = value.min(100);
		let track = slider(0..=100, value, change)
			.height(theme::BUTTON_HEIGHT)
			.style(move |t: &Theme, status| {
				let mut style = slider::default(t, status).with_circular_handle(theme::GAP);
				let color = if state.disabled {
					theme::SECONDARY
				} else {
					t.palette().primary
				};
				style.rail.backgrounds = (color.into(), theme::DIVIDER.into());
				style.rail.width = theme::GAP;
				style.rail.border = border::rounded(theme::UNIT);
				style.handle.background = color.into();
				style
			});
		let percent = Type::Section
			.text(format!("{value} %"))
			.width(56)
			.align_x(iced::alignment::Horizontal::Right);
		let line = row![label, track, percent]
			.align_y(Center)
			.spacing(theme::INSET)
			.padding([0., theme::INSET]);
		let content = container(line)
			.style(move |t: &Theme| container::background(state.fill()).border(state.border(t)));
		self.bind(
			content.into(),
			Some(KeyHandler::Action(Box::new(move |key, _| {
				Some(change(match key {
					Named::Home => 0,
					Named::End => 100,
					Named::ArrowLeft | Named::ArrowDown => value.saturating_sub(1),
					Named::ArrowRight | Named::ArrowUp => (value + 1).min(100),
					_ => return None,
				}))
			}))),
		)
	}
}

/// A single tab stop. Browsing moves the outline without committing a choice.
pub fn menu<M: Clone + 'static>(
	items: Vec<(&'static str, Control<M>)>,
	selected: usize,
	choose: impl Fn(usize) -> M,
) -> Element<'static, M> {
	let mut rows = Vec::new();
	for (index, (label, control)) in items.into_iter().enumerate() {
		let mut line = row![control.state.label(label), space().width(Fill)].align_y(Center);
		if index == selected {
			line = line.push(
				Type::Section
					.text("Vybrané")
					.style(|t: &Theme| text::Style {
						color: Some(t.palette().primary),
					}),
			);
		}
		rows.push((line.into(), control));
	}
	menu_rows(rows, choose)
}

/// Custom device and navigation rows use the same keyboard model as a text menu.
pub fn menu_rows<M: Clone + 'static>(
	items: Vec<(Element<'static, M>, Control<M>)>,
	choose: impl Fn(usize) -> M,
) -> Element<'static, M> {
	let enabled: Vec<_> = items
		.iter()
		.filter(|(_, c)| !c.state.disabled)
		.map(|(_, c)| c.focus.clone())
		.collect();
	let mut list = column![].spacing(theme::UNIT);
	let mut position = 0;
	for (index, (line, control)) in items.into_iter().enumerate() {
		let action = choose(index);
		let next = enabled.get(position + 1).or(enabled.first()).cloned();
		let previous = enabled
			.get(position.wrapping_sub(1))
			.or(enabled.last())
			.cloned();
		let first = enabled.first().cloned();
		let last = enabled.last().cloned();
		position += usize::from(!control.state.disabled);
		list =
			list.push(
				control.action(line, action.clone(), false, move |key, repeat| match key {
					Named::ArrowDown => next.clone(),
					Named::ArrowUp => previous.clone(),
					Named::Home => first.clone(),
					Named::End => last.clone(),
					_ => activate(key, repeat, &action),
				}),
			);
	}
	list.into()
}

/// Mount instead of the underlying form so it cannot receive input while modal.
pub fn dialog<M: Clone + 'static>(
	title: &'static str,
	body: Element<'static, M>,
	cancel: (Control<M>, M),
	confirm: (Control<M>, &'static str, M),
) -> Element<'static, M> {
	let actions = row![
		cancel.0.button("Zrušiť", cancel.1, false),
		confirm.0.button(confirm.1, confirm.2, true)
	]
	.spacing(theme::INSET);
	container(column![Type::Title.text(title), body, actions].spacing(theme::GROUP))
		.padding(theme::TEXT_INSET)
		.width(480)
		.style(|t: &Theme| theme::focus(t).shadow(iced::Shadow::default()))
		.into()
}

/// Shell actions leave keyboard focus in the query or the active application.
/// The surface routes shortcuts to the same action as the native button.
pub fn flat<'a, M: Clone + 'a>(
	content: impl Into<Element<'a, M>>,
	action: M,
	state: State,
) -> button::Button<'a, M> {
	button(content)
		.padding(0)
		.on_press_maybe((!state.disabled).then_some(action))
		.style(move |t: &Theme, status| {
			let mut edge = state.border(t).rounded(theme::TILE_RADIUS);
			let fill = match status {
				button::Status::Pressed => {
					edge = edge.width(theme::OUTLINE).color(theme::TEXT);
					theme::KEY
				}
				_ if state.focused => theme::SELECTION,
				_ if state.hover.is_some() => state.fill(),
				button::Status::Hovered => theme::SELECTION,
				_ => Color::TRANSPARENT,
			};
			button::Style {
				background: Some(fill.into()),
				border: edge,
				text_color: theme::TEXT,
				..Default::default()
			}
		})
}

pub fn key<M: 'static>(label: &'static str) -> Element<'static, M> {
	container(Type::Key.text(label).font(theme::BOLD))
		.padding([0, 10])
		.center_y(theme::KEY_HEIGHT)
		.style(|_| {
			container::background(theme::KEY).border(iced::border::rounded(theme::KEY_RADIUS))
		})
		.into()
}

pub fn hint<M: 'static>(shortcut: &'static str, label: &'static str) -> Element<'static, M> {
	row![
		key(shortcut),
		Type::Hint.text(label).color(theme::SECONDARY)
	]
	.spacing(theme::GAP)
	.align_y(Center)
	.into()
}
