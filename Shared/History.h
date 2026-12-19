#include <stdbool.h>
char *essay_history_run(const char *directory, const char *action, const char *argument);
void essay_history_free(char *result);
void *essay_watch_start(const char *folder);
bool essay_watch_due(void *handle);
void essay_watch_stop(void *handle);
#include <stdint.h>
#include <stddef.h>
unsigned char *essay_contents(const char *directory, int64_t id, size_t *size);
void essay_contents_free(unsigned char *buffer, size_t size);
