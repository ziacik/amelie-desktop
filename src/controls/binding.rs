//! Route keys to the same messages as pointer events. In particular, Iced's
//! slider normally handles Up/Down under the cursor, regardless of focus.
use iced::{
	Element, Event, Length, Rectangle, Renderer, Size, Theme,
	advanced::{
		Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
		widget::{Operation, Tree, operation::text_input::select_all},
	},
	keyboard::{self, Key, key::Named},
};

type Shortcut<M> = Box<dyn Fn(&keyboard::Event) -> Option<M>>;

pub(super) enum KeyHandler<M> {
	Action(Box<dyn Fn(Named, bool) -> Option<M>>),
	Query {
		id: &'static str,
		shortcut: Shortcut<M>,
	},
}

pub(super) struct Binding<M> {
	pub content: Element<'static, M>,
	pub focus: Option<M>,
	pub focused: bool,
	pub key: Option<KeyHandler<M>>,
}

impl<M: Clone> Widget<M, Theme, Renderer> for Binding<M> {
	fn children(&self) -> Vec<Tree> {
		vec![Tree::new(&self.content)]
	}

	fn diff(&self, tree: &mut Tree) {
		tree.diff_children(std::slice::from_ref(&self.content));
	}

	fn size(&self) -> Size<Length> {
		self.content.as_widget().size()
	}

	fn layout(
		&mut self,
		tree: &mut Tree,
		renderer: &Renderer,
		limits: &layout::Limits,
	) -> layout::Node {
		self.content
			.as_widget_mut()
			.layout(&mut tree.children[0], renderer, limits)
	}

	fn operate(
		&mut self,
		tree: &mut Tree,
		layout: Layout<'_>,
		renderer: &Renderer,
		operation: &mut dyn Operation,
	) {
		if self.focus.is_some() {
			self.content.as_widget_mut().operate(
				&mut tree.children[0],
				layout,
				renderer,
				operation,
			);
		}
	}

	fn update(
		&mut self,
		tree: &mut Tree,
		event: &Event,
		layout: Layout<'_>,
		cursor: mouse::Cursor,
		renderer: &Renderer,
		clipboard: &mut dyn Clipboard,
		shell: &mut Shell<'_, M>,
		viewport: &Rectangle,
	) {
		let Some(focus) = &self.focus else { return };
		match event {
			Event::Keyboard(
				press @ keyboard::Event::KeyPressed {
					key,
					repeat,
					modifiers,
					..
				},
			) => {
				if !self.focused {
					return;
				}
				if let Some(KeyHandler::Action(handle)) = &self.key {
					if let Key::Named(named) = key
						&& !modifiers.command()
						&& !modifiers.alt()
						&& !modifiers.logo()
						&& let Some(message) = handle(*named, *repeat)
					{
						shell.publish(message);
						shell.capture_event();
					}
					return;
				}
				if let Some(KeyHandler::Query { id, shortcut }) = &self.key
					&& let Some(message) = shortcut(press)
				{
					// Edits and shortcuts must reach the surface in input order.
					// A second edit batched with Tab replaces the previous query
					// even before Iced rebuilds the field for the instruction.
					if *key == Key::Named(Named::Tab) {
						let mut select = select_all::<()>((*id).into());
						self.operate(tree, layout, renderer, &mut select);
					}
					shell.publish(message);
					shell.capture_event();
					return;
				}
				// Leave dismissal to the owning surface, including during editing.
				if *key == Key::Named(Named::Escape) {
					return;
				}
			}
			Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
			| Event::Touch(iced::touch::Event::FingerPressed { .. }) => {
				if cursor.is_over(layout.bounds()) {
					shell.publish(focus.clone());
				} else if !matches!(self.key, Some(KeyHandler::Action(_))) {
					// Keep the caret on clicks in empty space. The surface explicitly
					// transfers native focus when another control takes it.
					return;
				}
			}
			_ => {}
		}
		self.content.as_widget_mut().update(
			&mut tree.children[0],
			event,
			layout,
			cursor,
			renderer,
			clipboard,
			shell,
			viewport,
		);
	}

	fn mouse_interaction(
		&self,
		tree: &Tree,
		layout: Layout<'_>,
		cursor: mouse::Cursor,
		viewport: &Rectangle,
		renderer: &Renderer,
	) -> mouse::Interaction {
		if self.focus.is_none() {
			return mouse::Interaction::None;
		}
		self.content.as_widget().mouse_interaction(
			&tree.children[0],
			layout,
			cursor,
			viewport,
			renderer,
		)
	}

	fn draw(
		&self,
		tree: &Tree,
		renderer: &mut Renderer,
		theme: &Theme,
		style: &renderer::Style,
		layout: Layout<'_>,
		cursor: mouse::Cursor,
		viewport: &Rectangle,
	) {
		self.content.as_widget().draw(
			&tree.children[0],
			renderer,
			theme,
			style,
			layout,
			cursor,
			viewport,
		);
	}
}
