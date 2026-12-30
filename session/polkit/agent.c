// The session agent is a separate, unprivileged process. Only this process
// assembles responses. The compositor gets display metadata and state changes.
#define _GNU_SOURCE
#define POLKIT_AGENT_I_KNOW_API_IS_SUBJECT_TO_CHANGE
#include <polkitagent/polkitagent.h>
#include <glib-unix.h>
#include <locale.h>
#include <pwd.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <unistd.h>

typedef struct {
	PolkitAgentListener parent;
	GTask *task;
	gulong cancel_handler;
	guint deadline;
	guint32 serial, step;
	char *cookie, *action, *summary;
	GPtrArray *identities;
	guint selected, attempts;
	PolkitAgentSession *session;
	char stage;
	char secret[1025];
	size_t used;
} Agent;

typedef PolkitAgentListenerClass AgentClass;
G_DEFINE_TYPE(Agent, agent, POLKIT_AGENT_TYPE_LISTENER)

static void clear_secret(Agent *a)
{
	explicit_bzero(a->secret, sizeof a->secret);
	a->used = 0;
}

// Only bounded, single-line metadata goes to the private display pipe.
static char *label(const char *text, size_t limit)
{
	if (!text || !g_utf8_validate(text, -1, NULL))
		return g_strdup("");
	GString *out = g_string_new(NULL);
	for (const char *p = text; *p && out->len < limit; p = g_utf8_next_char(p)) {
		gunichar c = g_utf8_get_char(p);
		if (g_unichar_isprint(c) && g_unichar_type(c) != G_UNICODE_FORMAT)
			g_string_append_unichar(out, c);
		else
			g_string_append_c(out, ' ');
	}
	return g_string_free(out, FALSE);
}

static void display(Agent *a, char stage, const char *prompt)
{
	a->stage = stage;
	a->step++;
	PolkitUnixUser *user = g_ptr_array_index(a->identities, a->selected);
	gint uid = polkit_unix_user_get_uid(user);
	struct passwd *pw = getpwuid(uid);
	g_autofree char *account = label(pw ? pw->pw_name : "", 64);
	g_autofree char *hint = label(prompt, 100);
	if (printf("%u\t%u\t%c\t%u\t%s (UID %d)\t%s\t%s\t%s\n",
			a->serial, a->step, stage, a->identities->len, account, uid,
			a->action, a->summary, hint) < 0 || fflush(stdout) == EOF)
		_exit(1);
}

static void end_session(Agent *a, gboolean cancel)
{
	clear_secret(a);
	if (!a->session)
		return;
	g_signal_handlers_disconnect_by_data(a->session, a);
	if (cancel)
		polkit_agent_session_cancel(a->session);
	g_clear_object(&a->session);
}

static void finish(Agent *a, gboolean approved)
{
	if (!a->task)
		return;
	end_session(a, TRUE);
	if (a->deadline)
		g_source_remove(a->deadline);
	a->deadline = 0;
	GCancellable *c = g_task_get_cancellable(a->task);
	if (c && a->cancel_handler)
		g_cancellable_disconnect(c, a->cancel_handler);
	a->cancel_handler = 0;
	display(a, approved ? 'D' : 'X', "");
	GTask *task = g_steal_pointer(&a->task);
	g_clear_pointer(&a->identities, g_ptr_array_unref);
	g_clear_pointer(&a->cookie, g_free);
	g_clear_pointer(&a->action, g_free);
	g_clear_pointer(&a->summary, g_free);
	if (approved)
		g_task_return_boolean(task, TRUE);
	else
		g_task_return_new_error(task, POLKIT_ERROR, POLKIT_ERROR_CANCELLED, "Cancelled");
	g_object_unref(task);
}

static gboolean timed_out(gpointer data)
{
	Agent *a = data;
	a->deadline = 0;
	finish(a, FALSE);
	return G_SOURCE_REMOVE;
}

static gboolean abort_requested(gpointer data)
{
	GTask *task = data;
	Agent *a = g_task_get_source_object(task);
	if (a->task == task)
		finish(a, FALSE);
	return G_SOURCE_REMOVE;
}

static void cancelled(GCancellable *c, gpointer data)
{
	(void)c;
	// Cancellation may originate off the main loop. Never disconnect a
	// cancellable while executing its own signal handler.
	g_idle_add_full(G_PRIORITY_HIGH, abort_requested, g_object_ref(data), g_object_unref);
}

static void completed(PolkitAgentSession *session, gboolean gained, gpointer data)
{
	Agent *a = data;
	if (session != a->session)
		return;
	end_session(a, FALSE);
	if (g_cancellable_is_cancelled(g_task_get_cancellable(a->task)))
		finish(a, FALSE);
	else if (gained)
		finish(a, TRUE);
	else if (a->attempts >= 3)
		finish(a, FALSE);
	else
		display(a, 'F', "");
}

static void request(PolkitAgentSession *session, const char *text, gboolean echo, gpointer data)
{
	(void)echo; // Mask every response, even if the PAM module allows echo.
	Agent *a = data;
	if (session == a->session) {
		clear_secret(a);
		display(a, 'P', text);
	}
}

static void start_session(Agent *a)
{
	a->attempts++;
	PolkitIdentity *who = g_ptr_array_index(a->identities, a->selected);
	a->session = polkit_agent_session_new(who, a->cookie);
	if (!a->session) {
		finish(a, FALSE);
		return;
	}
	g_signal_connect(a->session, "request", G_CALLBACK(request), a);
	g_signal_connect(a->session, "completed", G_CALLBACK(completed), a);
	display(a, 'B', "");
	polkit_agent_session_initiate(a->session);
}

static void begin(PolkitAgentListener *listener, const char *action, const char *message,
		const char *icon, PolkitDetails *details, const char *cookie, GList *identities,
		GCancellable *cancellable, GAsyncReadyCallback callback, gpointer data)
{
	(void)icon;
	(void)details;
	Agent *a = (Agent *)listener;
	GTask *task = g_task_new(listener, cancellable, callback, data);
	// Report the polkit cancellation error even for a requester-initiated
	// cancellation. Otherwise GTask replaces it with a generic GIO error.
	g_task_set_check_cancellable(task, FALSE);
	GPtrArray *users = g_ptr_array_new_with_free_func(g_object_unref);
	guint selected = 0;
	for (GList *p = identities; p; p = p->next) {
		if (!POLKIT_IS_UNIX_USER(p->data))
			continue;
		if (polkit_unix_user_get_uid(p->data) == (gint)getuid())
			selected = users->len;
		g_ptr_array_add(users, g_object_ref(p->data));
	}
	if (a->task || !users->len || !action || !*action || strlen(action) > 160 ||
			!cookie || !*cookie || g_cancellable_is_cancelled(cancellable)) {
		g_ptr_array_unref(users);
		g_task_return_new_error(task, POLKIT_ERROR, POLKIT_ERROR_CANCELLED, "Unavailable");
		g_object_unref(task);
		return;
	}
	a->serial++;
	a->step = 0;
	a->attempts = 0;
	a->task = task;
	a->cookie = g_strdup(cookie);
	a->action = label(action, 160);
	a->summary = label(message, 256);
	a->identities = users;
	a->selected = selected;
	if (cancellable)
		a->cancel_handler = g_cancellable_connect(cancellable, G_CALLBACK(cancelled), task, NULL);
	a->deadline = g_timeout_add_seconds(120, timed_out, a);
	display(a, 'R', "");
}

static gboolean begin_finish(PolkitAgentListener *listener, GAsyncResult *result, GError **error)
{
	g_return_val_if_fail(g_task_is_valid(result, listener), FALSE);
	return g_task_propagate_boolean(G_TASK(result), error);
}

static void agent_class_init(AgentClass *klass)
{
	klass->initiate_authentication = begin;
	klass->initiate_authentication_finish = begin_finish;
}

static void agent_init(Agent *a)
{
	(void)a;
}

// Commands are three native-endian u32 values over a private pipe. Every
// change of identity or challenge invalidates keys queued for the last step.
enum { PREVIOUS = 1, NEXT = 2, ERASE = 8, SUBMIT = 13, CANCEL = 27 };

static void input(Agent *a, guint32 id, guint32 step, guint32 key)
{
	if (!a->task || a->serial != id)
		return;
	if (key == CANCEL || g_cancellable_is_cancelled(g_task_get_cancellable(a->task))) {
		finish(a, FALSE);
		return;
	}
	if (step != a->step)
		return;
	if (a->stage == 'R' || a->stage == 'F') {
		if (key == SUBMIT)
			start_session(a);
		else if (key == PREVIOUS || key == NEXT) {
			guint n = a->identities->len;
			a->selected = (a->selected + (key == NEXT ? 1 : n - 1)) % n;
			display(a, 'R', "");
		}
		return;
	}
	if (a->stage != 'P' || !a->session)
		return;
	if (key == SUBMIT) {
		display(a, 'B', "");
		polkit_agent_session_response(a->session, a->secret);
		clear_secret(a);
	} else if (key == ERASE && a->used) {
		char *end = g_utf8_find_prev_char(a->secret, a->secret + a->used);
		explicit_bzero(end, a->secret + a->used - end);
		a->used = end - a->secret;
	} else if (g_unichar_validate(key) && g_unichar_isprint(key)) {
		int size = g_unichar_to_utf8(key, NULL);
		if (a->used + size >= sizeof a->secret) {
			finish(a, FALSE);
			return;
		}
		a->used += g_unichar_to_utf8(key, a->secret + a->used);
	}
}

static GMainLoop *loop;

static gboolean consume(gint fd, GIOCondition condition, gpointer data)
{
	guint32 packet[3];
	if (!(condition & G_IO_IN) || read(fd, packet, sizeof packet) != sizeof packet) {
		g_main_loop_quit(loop);
		return G_SOURCE_REMOVE;
	}
	input(data, packet[0], packet[1], packet[2]);
	explicit_bzero(packet, sizeof packet);
	return G_SOURCE_CONTINUE;
}

int main(void)
{
	setlocale(LC_ALL, "");
	struct stat info;
	if (fstat(STDIN_FILENO, &info) || !S_ISFIFO(info.st_mode) ||
			prctl(PR_SET_DUMPABLE, 0) || prctl(PR_SET_PDEATHSIG, SIGKILL))
		return 1;
	// Resolve our actual logind session, never a caller-provided session ID.
	PolkitSubject *subject = polkit_unix_session_new_for_process_sync(getpid(), NULL, NULL);
	if (!subject)
		return 1;
	Agent *agent = g_object_new(agent_get_type(), NULL);
	gpointer registration = polkit_agent_listener_register(POLKIT_AGENT_LISTENER(agent),
		POLKIT_AGENT_REGISTER_FLAGS_NONE, subject, NULL, NULL, NULL);
	g_object_unref(subject);
	if (!registration) {
		g_object_unref(agent);
		return 1;
	}
	loop = g_main_loop_new(NULL, FALSE);
	g_unix_fd_add(STDIN_FILENO, G_IO_IN | G_IO_HUP | G_IO_ERR, consume, agent);
	g_main_loop_run(loop);
	finish(agent, FALSE);
	polkit_agent_listener_unregister(registration);
	g_object_unref(agent);
	g_main_loop_unref(loop);
	return 0;
}
