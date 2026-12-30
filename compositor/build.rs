fn main() {
	#[cfg(feature = "standalone")]
	{
		println!("cargo:rerun-if-changed=src/cast/pipewire.c");
		let pw = pkg_config::Config::new()
			.atleast_version("0.3.50")
			.probe("libpipewire-0.3")
			.expect("install libpipewire-0.3-dev");
		cc::Build::new()
			.includes(pw.include_paths)
			.flag("-std=gnu11")
			.flag("-fno-strict-aliasing")
			.warnings_into_errors(true)
			.file("src/cast/pipewire.c")
			.compile("amelie-cast");
	}
}
