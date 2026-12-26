use super::{Desktop, Dmabuf, GlesRenderer, Result};
use smithay::{
	backend::renderer::ImportDma,
	delegate_dmabuf,
	wayland::dmabuf::{
		DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
	},
};
use std::{cell::RefCell, rc::Rc};

// Dispatch and drawing run sequentially on the same event loop. Import with
// the scanout renderer so its texture cache also serves subsequent draws.
pub(super) type SharedRenderer = Rc<RefCell<GlesRenderer>>;

impl Default for Buffers {
	fn default() -> Self {
		Self {
			state: DmabufState::new(),
			renderer: None,
		}
	}
}

pub(crate) struct Buffers {
	state: DmabufState,
	renderer: Option<SharedRenderer>,
}

impl Desktop {
	pub(crate) fn enable_dmabuf(&mut self, renderer: SharedRenderer, device: u64) -> Result<()> {
		let formats = renderer.borrow().dmabuf_formats();
		if formats.iter().next().is_none() {
			return Err("Chýbajú podporované formáty textúr.".into());
		}
		let feedback = DmabufFeedbackBuilder::new(device, formats).build()?;
		self.dmabuf
			.state
			.create_global_with_default_feedback::<Self>(&self.clients, &feedback);
		self.dmabuf.renderer = Some(renderer);
		Ok(())
	}
}

impl DmabufHandler for Desktop {
	fn dmabuf_state(&mut self) -> &mut DmabufState {
		&mut self.dmabuf.state
	}

	fn dmabuf_imported(&mut self, _: &DmabufGlobal, buffer: Dmabuf, notifier: ImportNotifier) {
		if let Some(renderer) = &self.dmabuf.renderer
			&& renderer.borrow_mut().import_dmabuf(&buffer, None).is_ok()
		{
			let _ = notifier.successful::<Self>();
		} else {
			notifier.failed();
		}
	}
}

delegate_dmabuf!(Desktop);
