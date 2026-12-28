//! Keep browsing separate from activation. Only release resolves a live window.
use super::{
	Desktop, Mapped, Result, State,
	geometry::{Position, Rect},
};
use amelie_actions::{Action, OutputId, WindowId};
use amelie_desktop::switcher::{Card, Layout};
use calloop::{LoopHandle, channel};
use smithay::{
	backend::{
		allocator::Fourcc,
		renderer::{
			element::{
				Kind,
				memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
				surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
				utils::{CropRenderElement, RescaleRenderElement},
			},
			gles::GlesRenderer,
		},
	},
	utils::Transform,
	wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};
use std::sync::{Arc, mpsc};

pub struct Selection {
	order: Vec<WindowId>,
	index: usize,
	output: OutputId,
	request: Option<Arc<Request>>,
	sheet: Option<(Arc<Request>, MemoryRenderBuffer)>,
}

struct Request {
	layout: Layout,
	cards: Vec<Card>,
	selected: usize,
	total: usize,
}

pub struct Worker {
	jobs: mpsc::Sender<Arc<Request>>,
	pub(super) private: String,
}

impl Worker {
	pub fn start<B: 'static>(handle: &LoopHandle<'static, State<B>>) -> Result<Self> {
		// Coalesce repeated steps. An old frame cannot revive a dismissed switcher
		// or replace a newer selection, even if both used the same index.
		let (jobs, queue) = mpsc::channel::<Arc<Request>>();
		let (ready, results) = channel::channel::<(Arc<Request>, Vec<u8>)>();
		handle.insert_source(results, |event, _, state| {
			let d = &mut state.desktop;
			if let channel::Event::Msg((request, pixels)) = event
				&& let Some(selection) = &mut d.selection
				&& selection
					.request
					.as_ref()
					.is_some_and(|latest| Arc::ptr_eq(latest, &request))
			{
				let layout = request.layout;
				let buffer = MemoryRenderBuffer::from_slice(
					&pixels,
					Fourcc::Abgr8888,
					(layout.width, layout.height),
					1,
					Transform::Normal,
					None,
				);
				selection.sheet = Some((request, buffer));
				d.redraw = true;
			}
		})?;
		std::thread::Builder::new()
			.name("switcher".into())
			.spawn(move || {
				amelie_desktop::theme::load_fonts();
				while let Ok(first) = queue.recv() {
					let job = queue.try_iter().last().unwrap_or(first);
					if let Ok(pixels) = job.layout.rasterize(&job.cards, job.selected, job.total)
						&& ready.send((job, pixels)).is_err()
					{
						break;
					}
				}
			})?;
		Ok(Self {
			jobs,
			private: std::env::var("AMELIE_PRIVATE_APPS").unwrap_or_default(),
		})
	}
}

impl Mapped {
	pub fn label(&self) -> String {
		with_states(self.surface.wl_surface(), |states| {
			let data = states
				.data_map
				.get::<XdgToplevelSurfaceData>()
				.unwrap()
				.lock()
				.unwrap();
			let title = data
				.title
				.as_deref()
				.filter(|s| !s.trim().is_empty())
				.or(data.app_id.as_deref().filter(|s| !s.trim().is_empty()))
				.unwrap_or("Okno");
			title
				.chars()
				.filter(|c| !c.is_control())
				.take(100)
				.collect()
		})
	}

	fn preview_allowed(&self, private: &str) -> bool {
		with_states(self.surface.wl_surface(), |states| {
			let data = states
				.data_map
				.get::<XdgToplevelSurfaceData>()
				.unwrap()
				.lock()
				.unwrap();
			data.app_id.as_deref().is_some_and(|id| {
				!id.is_empty()
					&& !private
						.split(',')
						.map(str::trim)
						.any(|app| app == "*" || app.eq_ignore_ascii_case(id))
			})
		})
	}
}

impl Desktop {
	pub fn preview_window(&self, id: WindowId) -> Option<&Mapped> {
		let worker = self.switcher.as_ref()?;
		let w = self.windows.iter().find(|w| w.id == id)?;
		(!self.locked()
			&& !w.committed_geometry.size.is_empty()
			&& w.preview_allowed(&worker.private))
		.then_some(w)
	}

	pub fn cancel_switch(&mut self) {
		self.redraw |= self.selection.take().is_some();
	}

	pub fn finish_switch(&mut self) {
		if let Some(selection) = self.selection.take() {
			self.redraw = true;
			let window = selection.order[selection.index];
			let _ = self.manual(Action::ActivateWindow { window });
		}
	}

	pub fn switch(&mut self, reverse: bool) {
		if self.seat.get_keyboard().unwrap().is_grabbed() {
			return;
		}
		if self.selection.is_none() {
			let Some(output) = self.front_to_back().next().and_then(|w| w.output) else {
				return;
			};
			let order: Vec<_> = self
				.front_to_back()
				.filter(|w| self.modal_target(w.id) == w.id)
				.map(|w| w.id)
				.collect();
			if order.len() < 2 {
				return;
			}
			self.selection = Some(Selection {
				order,
				index: 0,
				output,
				request: None,
				sheet: None,
			});
		}
		let selection = self.selection.as_mut().unwrap();
		let total = selection.order.len();
		selection.index = (selection.index + if reverse { total - 1 } else { 1 }) % total;
		let Some(worker) = &self.switcher else { return };
		let screen = self
			.screens
			.iter()
			.find(|s| s.id == selection.output)
			.unwrap();
		let size = screen.rect.size;
		let layout = Layout::new(size.w, size.h, total, selection.index);
		let cards = selection.order[layout.first..layout.first + layout.count]
			.iter()
			.map(|id| {
				let w = self.windows.iter().find(|w| w.id == *id).unwrap();
				Card {
					title: w.label(),
					preview: w.preview_allowed(&worker.private)
						&& !w.committed_geometry.size.is_empty(),
				}
			})
			.collect();
		let request = Arc::new(Request {
			layout,
			cards,
			selected: selection.index,
			total,
		});
		selection.request = Some(request.clone());
		let _ = worker.jobs.send(request);
	}

	pub fn switcher_elements(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
	) -> Result<Option<Overlay>> {
		let Some(selection) = &self.selection else {
			return Ok(None);
		};
		let Some((request, buffer)) = &selection.sheet else {
			return Ok(None);
		};
		let Some(screen) = self
			.screen(selection.output)
			.filter(|s| s.rect.overlaps(viewport) && !self.locked())
		else {
			return Ok(None);
		};
		let layout = request.layout;
		let area = screen.rect;
		let origin = area.loc - viewport.loc
			+ Position::from((
				(area.size.w - layout.width) / 2,
				(area.size.h - layout.height) / 2,
			));
		let sheet = MemoryRenderBufferRenderElement::from_buffer(
			renderer,
			origin.to_physical(1).to_f64(),
			buffer,
			None,
			None,
			None,
			Kind::Unspecified,
		)?;
		let output = Rect::new(area.loc - viewport.loc, area.size);
		let Some(sheet) = CropRenderElement::from_element(sheet, 1., output.to_physical(1)) else {
			return Ok(None);
		};
		let mut previews = Vec::new();
		for (slot, card) in request.cards.iter().enumerate() {
			if card.preview
				&& let Some(w) = self.preview_window(selection.order[layout.first + slot])
			{
				let (x, y, width, height) = layout.preview(slot);
				let target = Rect::new(origin + Position::from((x, y)), (width, height).into());
				w.add_thumbnail(renderer, target, output, &mut previews);
			}
		}
		let mut backdrop = screen.area;
		backdrop.loc -= viewport.loc;
		Ok(Some(Overlay {
			backdrop,
			sheet,
			previews,
		}))
	}
}

impl Mapped {
	/// Crop after scaling so a scrolled preview cannot cover the query or footer.
	pub fn add_thumbnail(
		&self,
		renderer: &mut GlesRenderer,
		target: Rect,
		clip: Rect,
		previews: &mut Previews,
	) {
		let bounds = self.committed_geometry;
		if target.size.is_empty() {
			return;
		}
		let scale = (target.size.w as f64 / bounds.size.w as f64)
			.min(target.size.h as f64 / bounds.size.h as f64);
		let size = bounds.size.to_f64().upscale(scale).to_i32_round();
		let pos = target.loc
			+ Position::from(((target.size.w - size.w) / 2, (target.size.h - size.h) / 2));
		let Some(visible) = Rect::new(pos, size).intersection(clip) else {
			return;
		};
		let tree: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
			render_elements_from_surface_tree(
				renderer,
				self.surface.wl_surface(),
				(pos - bounds.loc).to_physical(1),
				1.,
				1.,
				Kind::Unspecified,
			);
		previews.extend(tree.into_iter().filter_map(|element| {
			let scaled = RescaleRenderElement::from_element(element, pos.to_physical(1), scale);
			CropRenderElement::from_element(scaled, 1., visible.to_physical(1))
		}));
	}
}

pub type Previews =
	Vec<CropRenderElement<RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>>>;

pub struct Overlay {
	pub backdrop: Rect,
	pub sheet: CropRenderElement<MemoryRenderBufferRenderElement<GlesRenderer>>,
	pub previews: Previews,
}

#[cfg(test)]
mod tests;
