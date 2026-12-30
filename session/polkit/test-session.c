// Linked into the test executable only. No PAM or host authority is used.
#define POLKIT_AGENT_I_KNOW_API_IS_SUBJECT_TO_CHANGE
#include <polkitagent/polkitagent.h>
#include <string.h>

PolkitSubject *__wrap_polkit_unix_session_new_for_process_sync(gint pid,
		GCancellable *c, GError **error)
{
	(void)pid; (void)c; (void)error;
	return polkit_unix_session_new("isolated");
}

void __wrap_polkit_agent_session_initiate(PolkitAgentSession *session)
{
	g_signal_emit_by_name(session, "request", "Password:", FALSE);
}

void __wrap_polkit_agent_session_cancel(PolkitAgentSession *session)
{
	g_signal_emit_by_name(session, "completed", FALSE);
}

void __wrap_polkit_agent_session_response(PolkitAgentSession *session, const char *response)
{
	g_signal_emit_by_name(session, "completed", !strcmp(response, "brána"));
}
