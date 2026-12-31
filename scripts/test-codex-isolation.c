// Run instead of the static Codex client, with exactly the same private mounts.
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <net/if.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void empty(const char *path, const char *allowed) {
	DIR *dir = opendir(path);
	assert(dir);
	struct dirent *entry;
	while ((entry = readdir(dir))) {
		if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) continue;
		assert(allowed && !strcmp(entry->d_name, allowed));
	}
	closedir(dir);
}

int main(void) {
	assert(!strcmp(getenv("HOME"), "/client"));
	assert(!strcmp(getenv("CODEX_HOME"), "/client/codex"));
	assert(!strcmp(getenv("PATH"), "/bin"));
	const char *variables[] = {
		"XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS",
		"DBUS_SYSTEM_BUS_ADDRESS", "OPENAI_API_KEY", "SSH_AUTH_SOCK", "AMELIE_EXAMPLE_SECRET",
	};
	for (size_t i = 0; i < sizeof variables / sizeof *variables; ++i) {
		assert(!getenv(variables[i]));
	}
	const char *hidden[] = {
		"/home", "/usr", "/run", "/etc", "/opt", "/trial.py",
		"/tmp/task/PRIVATE_SAMPLE.txt", "/bin/sh", "/client/codex/auth.json",
	};
	for (size_t i = 0; i < sizeof hidden / sizeof *hidden; ++i) {
		assert(access(hidden[i], F_OK) == -1 && errno == ENOENT);
	}
	empty("/bin", "codex");
	empty("/client", "codex");
	empty("/client/codex", NULL);
	empty("/tmp/task", NULL);
	struct if_nameindex *interfaces = if_nameindex();
	assert(interfaces && interfaces[0].if_index && !strcmp(interfaces[0].if_name, "lo"));
	assert(!interfaces[1].if_index);
	if_freenameindex(interfaces);
	// Subprocess pipes are the only communication path besides private loopback.
	DIR *fds = opendir("/proc/self/fd");
	assert(fds);
	struct dirent *entry;
	while ((entry = readdir(fds))) {
		int fd = atoi(entry->d_name);
		assert(fd < 3 || fd == dirfd(fds));
	}
	closedir(fds);
	puts("isolation passed");
	return 0;
}
