#include <stdbool.h>
char *essay_history_run(const char *directory, const char *action, const char *argument);
void essay_history_free(char *result);
void *essay_activity_start(const char *directory, const char *session);
char *essay_activity_tick(void *handle, const char *sample);
char *essay_activity_stop(void *handle);
char *essay_activity_tools(void);
void essay_safari_group(const char *path);
char *essay_safari_reply(const char *path, const char *input);
void *essay_watch_start(const char *folder);
bool essay_watch_due(void *handle);
void essay_watch_stop(void *handle);
#include <stdint.h>
#include <stddef.h>
unsigned char *essay_contents(const char *directory, int64_t id, size_t *size);
void essay_contents_free(unsigned char *buffer, size_t size);
void *essay_workspaces_start(void);
char *essay_workspaces_poll(void *handle, const char *projects, bool wake);
void essay_workspaces_stop(void *handle);
char *essay_event_label(const char *kind, const char *flags, bool english);
bool essay_event_gap(const char *kind);
char *essay_coverage_overview(const char *events, bool english);
char *essay_browser_presence(const char *dir);
char *essay_browser_presence_for(const char *dir, const char *browser);
char *essay_gap_rows(const char *events, bool english);
char *essay_gap_reasons(const char *dir, const char *updates);
char *essay_agreements(const char *root, const char *id, const char *revision, bool english);
bool essay_backup_local(const char *projects, const char *output, const char *profile);
