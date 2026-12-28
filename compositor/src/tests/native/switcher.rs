use super::*;
use std::io::Read;

#[test]
fn alt_tab_defers_keyboard_stack_and_title_until_release() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let alt = Keycode::new(64);
	let start = |d: &mut Desktop| {
		d.key(alt, Pressed, 1);
		chord(d, &[23]);
	};
	start(&mut d);
	assert!(d.selection.is_none());
	d.key(alt, Released, 2);
	let a = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	start(&mut d);
	assert!(d.selection.is_none());
	d.key(alt, Released, 2);
	let b = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	let original = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	let (channel, mut panel) = UnixStream::pair().unwrap();
	panel.set_nonblocking(true).unwrap();
	d.panel_channel = Some(channel);
	original.top.set_title("C\n".into());
	a.top.set_title("A".into());
	b.top.set_title("B".into());
	sync(&mut d, &mut c);
	let mut line = [0; 3];
	panel.read_exact(&mut line).unwrap();
	assert_eq!(&line, b"TC\n");
	c.keys.clear();
	c.releases.clear();
	start(&mut d);
	chord(&mut d, &[23]);
	chord(&mut d, &[50, 23]);
	chord(&mut d, &[38]);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&original.root));
	assert_eq!(c.keys, [56, 42, 30]);
	assert_eq!(scene(&d, 0), [original.id, b.id, a.id]);
	assert!(panel.read(&mut line).is_err());
	chord(&mut d, &[9]); // Esc is consumed, including its release.
	assert!(d.selection.is_none());
	d.key(alt, Released, 2);
	sync(&mut d, &mut c);
	assert_eq!(c.releases, [42, 30, 56]);
	assert_eq!(c.keyboard.as_ref(), Some(&original.root));
	assert_eq!(scene(&d, 0), [original.id, b.id, a.id]);

	start(&mut d);
	d.host_focus(false); // Synthesized releases must not commit the selection.
	d.host_focus(true);
	assert_eq!(scene(&d, 0), [original.id, b.id, a.id]);
	assert!(d.selection.is_none());
	start(&mut d);
	chord(&mut d, &[23]);
	chord(&mut d, &[50, 23]);
	d.key(alt, Released, 2);
	chord(&mut d, &[39]);
	sync(&mut d, &mut c);
	assert_eq!(c.keys.last(), Some(&31));
	assert_eq!(c.keyboard.as_ref(), Some(&b.root));
	assert_eq!(scene(&d, 0), [b.id, original.id, a.id]);
	panel.read_exact(&mut line).unwrap();
	assert_eq!(&line, b"TB\n");
	assert!(panel.read(&mut line).is_err());

	start(&mut d);
	original.close();
	sync(&mut d, &mut c);
	assert!(d.selection.is_none());
	d.key(alt, Released, 2);
	assert_eq!(scene(&d, 0), [b.id, a.id]);
	assert_eq!(c.keyboard.as_ref(), Some(&b.root));
}
